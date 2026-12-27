#!/usr/bin/env bash
# MB-090: post a run comment (from `minbit run-comment`) on the digest issue, at most once per
# run id. Skips the post only when `minbit run-posted` finds a comment for this session that
# `minbit usage|digest --runs` would count (same parser, same checks). If the lookup fails, posts
# nothing and exits non-zero (never treats a failed lookup as "not posted yet"). Readers
# deduplicate by run id anyway (docs/run-comments.md).
# Set MINBIT to a built binary to skip `cargo run`.
# Usage: scripts/post-run-comment.sh <session URL> <comment file>
set -euo pipefail
SESSION="${1:?usage: post-run-comment.sh <session URL> <comment file>}"
FILE="${2:?usage: post-run-comment.sh <session URL> <comment file>}"
DIR=$(cd "$(dirname "$0")" && pwd)
minbit() {
  if [ -n "${MINBIT:-}" ]; then "$MINBIT" "$@"; else
    cargo run -q --manifest-path "$DIR/../core/Cargo.toml" -- "$@"
  fi
}
grep -qF "\"session\":\"$SESSION\"" "$FILE" || {
  echo "post-run-comment.sh: $FILE is not a run comment for $SESSION" >&2
  exit 1
}
existing=$(mktemp)
trap 'rm -f "$existing"' EXIT
# A run posts at its end, so its comment (if any) is at most a few hours old.
"$DIR/run-comments.sh" "$(date -u -d '2 days ago' +%FT%TZ)" >"$existing"
# Exit 0: already posted. Exit 3: not posted. Anything else: lookup failed, post nothing.
set +e
minbit run-posted --runs "$existing" --session "$SESSION"
rc=$?
set -e
case $rc in
  0) exit 0 ;;
  3) gh api -X POST repos/MinBitOrg/minbit/issues/15/comments -F body=@"$FILE" --jq .html_url ;;
  *) echo "post-run-comment.sh: lookup failed (minbit exit $rc); nothing posted" >&2; exit "$rc" ;;
esac
