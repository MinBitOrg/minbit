#!/usr/bin/env bash
# MB-090: print the digest issue's comments updated at or after SINCE, as JSON arrays back to
# back, for `minbit usage --runs <file>` / `minbit digest --runs <file>` (docs/run-comments.md).
# Requires: gh (authenticated) and jq. Pages one by one (`--paginate` can stop after page 1).
# Usage: scripts/run-comments.sh <since RFC 3339> [owner/repo] [issue] > runs.json
set -euo pipefail
SINCE="${1:?usage: run-comments.sh <since RFC 3339> [owner/repo] [issue]}"
REPO="${2:-MinBitOrg/minbit}"
ISSUE="${3:-15}"
SINCE_UTC=$(date -u -d "$SINCE" +%Y-%m-%dT%H:%M:%SZ)

page=1
while :; do
  batch=$(gh api "repos/$REPO/issues/$ISSUE/comments?since=$SINCE_UTC&per_page=100&page=$page" \
    --jq '[.[] | {id, body, author_association, created_at}]')
  echo "$batch"
  [ "$(jq length <<<"$batch")" -lt 100 ] && break
  page=$((page + 1))
done
