#!/usr/bin/env bash
# MB-090: post a run comment (from `minbit run-comment`) on the digest issue, at most once per
# run id. Skips the post only when a trusted comment already carries a run-comment marker with
# this session; if the lookup fails, posts nothing and exits non-zero (never treats a failed
# lookup as "not posted yet"). Readers deduplicate by run id anyway (docs/run-comments.md).
# A comment suppresses the post only if `minbit` would count it: trusted author, body within
# 16 KiB, and a marked entry that parses with this session, a ts, a task, a summary and an outcome
# other than pr_opened.
# Usage: scripts/post-run-comment.sh <session URL> <comment file>
set -euo pipefail
SESSION="${1:?usage: post-run-comment.sh <session URL> <comment file>}"
FILE="${2:?usage: post-run-comment.sh <session URL> <comment file>}"
DIR=$(cd "$(dirname "$0")" && pwd)
grep -qF "\"session\":\"$SESSION\"" "$FILE" || {
  echo "post-run-comment.sh: $FILE is not a run comment for $SESSION" >&2
  exit 1
}
existing=$(mktemp)
trap 'rm -f "$existing"' EXIT
# A run posts at its end, so its comment (if any) is at most a few hours old.
"$DIR/run-comments.sh" "$(date -u -d '2 days ago' +%FT%TZ)" >"$existing"
n=$(jq -s --arg s "$SESSION" '[.[][]
  | select(.author_association == "OWNER" or .author_association == "MEMBER"
           or .author_association == "COLLABORATOR")
  | (.body // "") | select(utf8bytelength <= 16384)
  | (split("<!-- minbit-run ") | .[1] // "") | select(contains("-->"))
  | (split("-->") | .[0] | try fromjson catch null)
  | select(type == "object" and .session == $s and (.ts | type) == "string"
           and (.task | type) == "string" and (.summary | type) == "string"
           and (.outcome | type) == "string" and .outcome != "pr_opened")] | length' "$existing")
if [ "$n" -gt 0 ]; then
  echo "run comment for $SESSION already posted"
  exit 0
fi
gh api -X POST repos/MinBitOrg/minbit/issues/15/comments -F body=@"$FILE" --jq .html_url
