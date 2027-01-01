#!/usr/bin/env bash
# MOBILE-B22: fails when docs/api/v1.json breaks an app that was written against an earlier commit's.
#   scripts/build/api-breaking.sh [commit, origin/main by default]
# Needs Go, which builds the checker at a pinned version.
set -euo pipefail

cd "$(dirname "$0")/../.."

document=docs/api/v1.json
base="${1:-origin/main}"
git rev-parse --quiet --verify "$base^{commit}" >/dev/null || { echo "No commit $base here." >&2; exit 1; }

if ! git cat-file -e "$base:$document" 2>/dev/null; then
    echo "$base has no $document yet: nothing to compare with."
    exit 0
fi

before="$(mktemp --suffix=.json)"
trap 'rm -f "$before"' EXIT
git show "$base:$document" >"$before"

go run github.com/oasdiff/oasdiff@v1.47.0 breaking --fail-on WARN "$before" "$document"
