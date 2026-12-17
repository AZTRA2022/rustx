#!/usr/bin/env bash
# Every application under apps/ with a headless.txt, run by the native engine
# with no window (RUSTX_HEADLESS): each step must pass and the page must not
# fail on the way. `scripts/headless.sh counter zoo` runs only those.
set -u
cd "$(dirname "$0")/.."
apps=("$@")
if [ ${#apps[@]} -eq 0 ]; then
  for f in apps/*/headless.txt; do apps+=("$(basename "$(dirname "$f")")"); done
fi
failed=()
for app in "${apps[@]}"; do
  script="apps/$app/headless.txt"
  [ -f "$script" ] || { echo "== $app: no headless.txt"; failed+=("$app"); continue; }
  echo "== $app"
  # Comment lines out; the rest, one step a line.
  steps=$(grep -v '^\s*#' "$script")
  RUSTX_HEADLESS="$steps" cargo run -q -p "$app" > "/tmp/rustx-headless-$app.log" 2>&1
  status=$?
  grep -v 'homepage\|repository\|^warning: \|^\s*|\|^\s*=\|^\s*-->\|^help:\|^[0-9]* |\|^$' "/tmp/rustx-headless-$app.log" | tail -20
  [ $status -eq 0 ] || failed+=("$app")
done
if [ ${#failed[@]} -ne 0 ]; then
  echo "FAILED: ${failed[*]}"
  exit 1
fi
echo "all passed: ${apps[*]}"
