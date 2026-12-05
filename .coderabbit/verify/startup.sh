#!/usr/bin/env bash
# CodeRabbit Verify — startup script (runs with `bash -e` from the repository root).
# Serves the built portal (setup.sh must have run) in the background and waits until it answers.
set -euo pipefail

PORT="${PORT:-8080}"
LOG="${PORTAL_LOG:-/tmp/minbit-portal.log}"
URL="http://127.0.0.1:${PORT}/"
DEADLINE_SECONDS="${STARTUP_TIMEOUT:-60}"

# True only if the service on $PORT answers with the MinBit portal's index page.
portal_answers() {
  local body
  body="$(curl -fsS --connect-timeout 2 --max-time 5 "$URL" 2>/dev/null)" || return 1
  grep -q '<div id="root">' <<<"$body" && grep -q '<title>MinBit Portal' <<<"$body"
}

if portal_answers; then
  echo "portal already serving on $URL"
  exit 0
fi
if curl -s -o /dev/null --connect-timeout 2 --max-time 5 "$URL" 2>/dev/null; then
  echo "port $PORT is in use by something that is not the MinBit portal" >&2
  exit 1
fi

cd portal
[ -f dist/index.html ] || npm run build
nohup npx --no-install vite preview --host 0.0.0.0 --port "$PORT" --strictPort >"$LOG" 2>&1 &
echo $! > /tmp/minbit-portal.pid

end=$((SECONDS + DEADLINE_SECONDS))
while [ "$SECONDS" -lt "$end" ]; do
  if portal_answers; then
    echo "portal ready on $URL (pid $(cat /tmp/minbit-portal.pid))"
    exit 0
  fi
  sleep 1
done
echo "portal did not answer on $URL within ${DEADLINE_SECONDS}s; last log lines:" >&2
tail -n 40 "$LOG" >&2
exit 1
