#!/usr/bin/env bash
# MB-090: print the digest issue's (#15, MinBitOrg/minbit) comments updated at or after SINCE, as
# JSON arrays back to back, for `minbit usage --runs <file>` / `minbit digest --runs <file>`
# (docs/run-comments.md). The source is fixed: comments from any other issue are not MinBit runs.
# Requires: gh (authenticated) and jq. Pages one by one (`--paginate` can stop after page 1) and
# fails past MAX_PAGES pages, so a comment flood cannot stall the reader. Prints nothing unless
# every page was read, so a failure never leaves partial JSON behind.
# Usage: scripts/run-comments.sh <since RFC 3339> > runs.json
set -euo pipefail
SINCE="${1:?usage: run-comments.sh <since RFC 3339>}"
REPO="MinBitOrg/minbit"
ISSUE=15
MAX_PAGES=20
SINCE_UTC=$(date -u -d "$SINCE" +%Y-%m-%dT%H:%M:%SZ)

out=$(mktemp)
trap 'rm -f "$out"' EXIT
page=1
while :; do
  batch=$(gh api "repos/$REPO/issues/$ISSUE/comments?since=$SINCE_UTC&per_page=100&page=$page" \
    --jq '[.[] | {id, body, author_association, created_at}]')
  n=$(jq length <<<"$batch")
  if [ "$page" -gt "$MAX_PAGES" ]; then
    # Exactly MAX_PAGES full pages is allowed; any comment beyond them is not.
    if [ "$n" -gt 0 ]; then
      echo "run-comments.sh: more than $((MAX_PAGES * 100)) comments since $SINCE_UTC; refusing" >&2
      exit 1
    fi
    break
  fi
  echo "$batch" >>"$out"
  [ "$n" -lt 100 ] && break
  page=$((page + 1))
done
cat "$out"
