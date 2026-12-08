#!/usr/bin/env bash
# MB-033: print the PRs merged at or after SINCE, each with the files it changed (for a rename,
# both the old and the new path), as JSON for `minbit site-refresh --merged <file>`.
# Requires: gh (authenticated) and jq.
# Usage: scripts/merged-files.sh <since RFC 3339> [owner/repo] > merged-files.json
set -euo pipefail
SINCE="${1:?usage: merged-files.sh <since RFC 3339> [owner/repo]}"
REPO="${2:-MinBitOrg/minbit}"
SINCE_UTC=$(date -u -d "$SINCE" +%Y-%m-%dT%H:%M:%SZ)

# Most recently updated closed PRs first; a PR merged after SINCE was updated after SINCE too.
rows=$(mktemp)
trap 'rm -f "$rows"' EXIT
page=1
while :; do
  batch=$(gh api "repos/$REPO/pulls?state=closed&sort=updated&direction=desc&per_page=100&page=$page" \
    --jq '[.[] | {number, html_url, merged_at, updated_at}]')
  jq -r --arg s "$SINCE_UTC" '.[] | select(.merged_at != null and .merged_at >= $s)
    | "\(.number)|\(.html_url)|\(.merged_at)"' <<<"$batch" >>"$rows"
  [ "$(jq length <<<"$batch")" -lt 100 ] && break
  [ "$(jq -r --arg s "$SINCE_UTC" '.[-1].updated_at < $s' <<<"$batch")" = true ] && break
  page=$((page + 1))
done

echo '['
first=1
while IFS='|' read -r number url merged; do
  # Every page of files (GitHub lists at most 3000 per PR).
  files='[]'
  fpage=1
  while :; do
    fbatch=$(gh api "repos/$REPO/pulls/$number/files?per_page=100&page=$fpage" \
      --jq '[.[] | [.filename, (.previous_filename // empty)]]')
    files=$(jq -c --argjson b "$fbatch" '. + ($b | add // [])' <<<"$files")
    # Count files, not paths: a rename adds two paths for one entry.
    [ "$(jq length <<<"$fbatch")" -lt 100 ] && break
    fpage=$((fpage + 1))
  done
  [ $first -eq 1 ] || echo ','
  first=0
  jq -cn --argjson n "$number" --arg u "$url" --arg m "$merged" --argjson f "$files" \
    '{number: $n, html_url: $u, merged_at: $m, files: ($f | unique)}'
done <"$rows"
echo ']'
