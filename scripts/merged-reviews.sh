#!/usr/bin/env bash
# MB-025: print the PRs merged at or after SINCE, each with the check runs of its merged head
# commit, as JSON for `minbit digest --merged <file>`. Requires: gh (authenticated) and jq.
# Usage: scripts/merged-reviews.sh <since RFC 3339> [owner/repo] > merged.json
set -euo pipefail
SINCE="${1:?usage: merged-reviews.sh <since RFC 3339> [owner/repo]}"
REPO="${2:-MinBitOrg/minbit}"
SINCE_UTC=$(date -u -d "$SINCE" +%Y-%m-%dT%H:%M:%SZ)

# Most recently updated closed PRs first; a PR merged after SINCE was updated after SINCE too.
rows=$(mktemp)
trap 'rm -f "$rows"' EXIT
page=1
while :; do
  batch=$(gh api "repos/$REPO/pulls?state=closed&sort=updated&direction=desc&per_page=100&page=$page" \
    --jq '[.[] | {html_url, merged_at, updated_at, sha: .head.sha}]')
  jq -r --arg s "$SINCE_UTC" '.[] | select(.merged_at != null and .merged_at >= $s)
    | "\(.html_url)|\(.merged_at)|\(.sha)"' <<<"$batch" >>"$rows"
  [ "$(jq length <<<"$batch")" -lt 100 ] && break
  [ "$(jq -r --arg s "$SINCE_UTC" '.[-1].updated_at < $s' <<<"$batch")" = true ] && break
  page=$((page + 1))
done

echo '['
first=1
while IFS='|' read -r url merged sha; do
  # Every page of check runs, so a review beyond the first 100 runs still counts.
  runs='[]'
  cpage=1
  while :; do
    cbatch=$(gh api "repos/$REPO/commits/$sha/check-runs?filter=all&per_page=100&page=$cpage" \
      --jq '[.check_runs[] | {name, conclusion, app: {id: .app.id}, output: {summary: .output.summary}}]')
    runs=$(jq -c --argjson b "$cbatch" '. + $b' <<<"$runs")
    [ "$(jq length <<<"$cbatch")" -lt 100 ] && break
    cpage=$((cpage + 1))
  done
  [ $first -eq 1 ] || echo ','
  first=0
  jq -cn --arg u "$url" --arg m "$merged" --argjson r "$runs" \
    '{html_url: $u, merged_at: $m, check_runs: $r}'
done < <(sort -u "$rows")  # a PR updated mid-scan can appear on two pages
echo ']'
