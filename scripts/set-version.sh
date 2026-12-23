#!/bin/sh
# Sets rustx's version everywhere it is written, from one argument:
#
#     scripts/set-version.sh 0.7.0
#
# The truth is `version` in `[workspace.package]` of the root Cargo.toml.
# Every framework crate reads it (`version.workspace = true`), the CLI
# writes it into new projects (CARGO_PKG_VERSION) and the site reads it at
# build time (site/lib/rustx-version.ts). What cannot read it is a copy,
# and this script rewrites every copy:
#
#   - Cargo.toml: [workspace.package] and the rustx-* [workspace.dependencies]
#   - editors/vscode/package.json and package-lock.json
#   - README.md, crates/rustx/README.md, crates/rustx-dom/README.md
#   - Cargo.lock (the workspace's own entries, offline)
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
if [ "$old" = "$new" ]; then
  echo "already $new"
  exit 0
fi

# Dots in the old version are literal in a sed pattern.
o=$(printf '%s' "$old" | sed 's/\./\\./g')

# `sed -i` differs between GNU and BSD: write a temporary file instead.
edit() {
  file=$1
  shift
  sed "$@" "$file" > "$file.set-version" && mv "$file.set-version" "$file"
}

edit Cargo.toml \
  -e "/^\[workspace\.package\]/,/^\[/s/^version = \"$o\"/version = \"$new\"/" \
  -e "/^\[workspace\.dependencies\]/,/^\[/s/^\(rustx-[a-z-]* = {.*version = \"\)$o\"/\1$new\"/"

edit editors/vscode/package.json -e "1,10s/\"version\": \"$o\"/\"version\": \"$new\"/"
edit editors/vscode/package-lock.json -e "1,12s/\"version\": \"$o\"/\"version\": \"$new\"/"

edit README.md \
  -e "s/The workspace is \`$o\`/The workspace is \`$new\`/" \
  -e "s/all published at \`$o\`/all published at \`$new\`/" \
  -e "s/rustx-framework-extension-$o\.vsix/rustx-framework-extension-$new.vsix/"

for readme in crates/rustx/README.md crates/rustx-dom/README.md; do
  edit "$readme" -e "s/package = \"rustx-app\", version = \"$o\"/package = \"rustx-app\", version = \"$new\"/"
done

if command -v cargo > /dev/null 2>&1; then
  cargo metadata --format-version 1 --offline > /dev/null
fi

echo "$old -> $new"
echo "Left to do: a '## $new' section in CHANGELOG.md, then"
echo "  cargo test -p rustx-cli --test one_version"
