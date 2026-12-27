#!/usr/bin/env bash
# MB-090: print the digest issue's (#15, MinBitOrg/minbit) comments updated at or after SINCE, as
# JSON arrays back to back, for `minbit usage --runs <file>` / `minbit digest --runs <file>`
# (docs/run-comments.md). The source is fixed: comments from any other issue are not MinBit runs.
# Requires: gh (authenticated) and jq. Pages one by one (`--paginate` can stop after page 1) and
# fails past MAX_PAGES, so a comment flood cannot stall the reader.
# Usage: scripts/run-comments.sh <since RFC 3339> > runs.json
set -euo pipefail
SINCE="${1:?usage: run-comments.sh <since RFC 3339>}"
REPO="MinBitOrg/minbit"
ISSUE=15
MAX_PAGES=20
SINCE_UTC=$(date -u -d "$SINCE" +%Y-%m-%dT%H:%M:%SZ)

page=1
while :; do
  batch=$(gh api "repos/$REPO/issues/$ISSUE/comments?since=$SINCE_UTC&per_page=100&page=$page" \
    --jq '[.[] | {id, body, author_association, created_at}]')
  echo "$batch"
  [ "$(jq length <<<"$batch")" -lt 100 ] && break
  if [ "$page" -ge "$MAX_PAGES" ]; then
    echo "run-comments.sh: more than $((MAX_PAGES * 100)) comments since $SINCE_UTC; refusing" >&2
    exit 1
  fi
  page=$((page + 1))
done
