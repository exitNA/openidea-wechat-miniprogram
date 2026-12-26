#!/usr/bin/env bash
# Repeat immediately before each irreversible operation. Any API failure stops release.
set -euo pipefail
: "${RELEASE_TAG:?Missing tested tag}"
test "$GITHUB_REF" = refs/heads/main
test "$GITHUB_REF_PROTECTED" = true
test "$GITHUB_SHA" = "$TESTED_SHA"
test "$(git rev-parse HEAD)" = "$GITHUB_SHA"
python3 scripts/ci/package.py > /dev/null

repo="repos/$GITHUB_REPOSITORY"
main=$(gh api "$repo/branches/main" --jq 'select(.protected == true) | .commit.sha')
tag=$(gh api "$repo/commits/refs/tags/$RELEASE_TAG" --jq .sha)
if [[ "$main" != "$GITHUB_SHA" || "$tag" != "$GITHUB_SHA" ]]; then
  echo "Protected main, remote tag and tested commit must still match" >&2
  exit 1
fi
tags=$(gh api --paginate "$repo/releases?per_page=100" --jq '.[].tag_name')
if grep -Fxq "$RELEASE_TAG" <<< "$tags"; then
  echo "Release or draft already exists for this tag" >&2
  exit 1
fi
