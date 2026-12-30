#!/bin/sh
# Sets rustx's version everywhere it is written, from one argument:
#
#     scripts/set-version.sh 0.9.0
#
# The truth is `version` in `[workspace.package]` of the root Cargo.toml.
# Every framework crate reads it (`version.workspace = true`), the CLI
# writes it into new projects (CARGO_PKG_VERSION) and the site reads it at
# build time (site/lib/rustx-version.ts). What cannot read it is a copy,
# and this script rewrites every copy:
#
#   - Cargo.toml: [workspace.package] and the rustx-* [workspace.dependencies]
#   - editors/vscode/package.json and package-lock.json
#   - README.md and every crates/*/README.md
#   - Cargo.lock (the workspace's own entries, offline)
#
# Each copy is rewritten from whatever version it holds, then checked: the
# script fails, naming the file, if one still lacks the new version. Run it
# again with the current version to repair copies that drifted.
#
# CHANGELOG.md is not written: a release needs its `## X.Y.Z` section, and
# crates/rustx-cli/tests/one_version.rs fails until it has one.
# POSIX sh and sed only.
set -eu

new=${1:-}
case $new in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) echo "usage: $0 X.Y.Z" >&2; exit 2 ;;
esac

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

old=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\([^"]*\)"/\1/p' Cargo.toml)
if [ -z "$old" ]; then
  echo "no version in [workspace.package] of Cargo.toml" >&2
  exit 1
fi

# Every copy is rewritten from the version it holds, whatever it is: a copy
# that had drifted from the workspace before this run is put right too.
v='[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*'
minor=$(printf '%s' "$new" | cut -d. -f1-2)

# `sed -i` differs between GNU and BSD: write a temporary file instead.
edit() {
  file=$1
  shift
  sed "$@" "$file" > "$file.set-version" && mv "$file.set-version" "$file"
}

edit Cargo.toml \
  -e "/^\[workspace\.package\]/,/^\[/s/^version = \"$v\"/version = \"$new\"/" \
  -e "/^\[workspace\.dependencies\]/,/^\[/s/^\(rustx-[a-z-]* = {.*version = \"\)$v\"/\1$new\"/"

edit editors/vscode/package.json -e "1,10s/\"version\": \"$v\"/\"version\": \"$new\"/"
edit editors/vscode/package-lock.json -e "1,12s/\"version\": \"$v\"/\"version\": \"$new\"/"

edit README.md \
  -e "s/The workspace is \`$v\`/The workspace is \`$new\`/" \
  -e "s/all published at \`$v\`/all published at \`$new\`/" \
  -e "s/rustx-framework-extension-$v\.vsix/rustx-framework-extension-$new.vsix/"

# Every crate's README: `package = "rustx-app", version = "X.Y.Z"` takes the
# whole version, `rustx-os = "X.Y"` the major and minor.
for readme in crates/*/README.md; do
  edit "$readme" \
    -e "s/package = \"rustx-app\", version = \"$v\"/package = \"rustx-app\", version = \"$new\"/" \
    -e "s/^\(rustx-[a-z-]* = \"\)[0-9][0-9.]*\"\$/\1$minor\"/"
done

# Each copy must now say the new version: a pattern that matched nothing
# (a line reworded since) fails here, not on crates.io.
missing=0
expect() {
  if ! grep -qF "$2" "$1"; then
    echo "$1 does not say: $2" >&2
    missing=1
  fi
}
expect Cargo.toml "version = \"$new\""
expect editors/vscode/package.json "\"version\": \"$new\""
expect editors/vscode/package-lock.json "\"version\": \"$new\""
expect README.md "The workspace is \`$new\`"
expect README.md "all published at \`$new\`"
expect README.md "rustx-framework-extension-$new.vsix"
for readme in crates/rustx/README.md crates/rustx-dom/README.md; do
  expect "$readme" "package = \"rustx-app\", version = \"$new\""
done
stale=$(grep -n "^rustx-[a-z-]* = \"[0-9]" crates/*/README.md | grep -v "= \"$minor\"\$" || true)
if [ -n "$stale" ]; then
  echo "a crate README names another version:" >&2
  echo "$stale" >&2
  missing=1
fi
if [ "$missing" -ne 0 ]; then
  echo "set-version: copies left behind, see above" >&2
  exit 1
fi

if command -v cargo > /dev/null 2>&1; then
  cargo metadata --format-version 1 --offline > /dev/null
fi

echo "$old -> $new"
echo "Left to do: a '## $new' section in CHANGELOG.md, then"
echo "  cargo test -p rustx-cli --test one_version"
