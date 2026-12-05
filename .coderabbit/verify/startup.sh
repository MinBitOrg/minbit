#!/usr/bin/env bash
# CodeRabbit Verify — startup script (runs with `bash -e` from the repository root).
# Serves the built portal (setup.sh must have run) in the background and waits until it answers.
# The whole script, prechecks included, finishes within STARTUP_TIMEOUT seconds (default 60).
set -euo pipefail

PORT="${PORT:-8080}"
LOG="${PORTAL_LOG:-/tmp/minbit-portal.log}"
URL="http://127.0.0.1:${PORT}/"
DEADLINE_SECONDS="${STARTUP_TIMEOUT:-60}"

DEADLINE=$((SECONDS + DEADLINE_SECONDS))

# Seconds left before the overall deadline (0 when it has passed).
remaining() { local r=$((DEADLINE - SECONDS)); [ "$r" -gt 0 ] && echo "$r" || echo 0; }

# True only if the service on $PORT answers with the MinBit portal's index page.
# Each request is capped at 5 s and never runs past the deadline.
portal_answers() {
  local body t
  t="$(remaining)"; [ "$t" -gt 0 ] || return 1
  [ "$t" -lt 5 ] || t=5
  body="$(curl -fsS --connect-timeout "$t" --max-time "$t" "$URL" 2>/dev/null)" || return 1
  grep -q '<div id="root">' <<<"$body" && grep -q '<title>MinBit Portal' <<<"$body"
}

if portal_answers && [ "$SECONDS" -lt "$DEADLINE" ]; then
  echo "portal already serving on $URL"
  exit 0
fi
# Something else answering on the port? (curl treats --max-time 0 as "no limit", so use at least 1 s.)
t="$(remaining)"; [ "$t" -ge 1 ] || t=1; [ "$t" -lt 5 ] || t=5
if curl -s -o /dev/null --connect-timeout "$t" --max-time "$t" "$URL" 2>/dev/null; then
  echo "port $PORT is in use by something that is not the MinBit portal" >&2
  exit 1
fi

cd portal
if [ ! -f dist/index.html ]; then
  echo "portal/dist is missing: run .coderabbit/verify/setup.sh first (startup does not build)" >&2
  exit 1
fi
if [ "$(remaining)" -le 0 ]; then
  echo "startup deadline (${DEADLINE_SECONDS}s) passed before the server could start" >&2
  exit 1
fi
nohup npx --no-install vite preview --host 0.0.0.0 --port "$PORT" --strictPort >"$LOG" 2>&1 &
echo $! > /tmp/minbit-portal.pid

while [ "$(remaining)" -gt 0 ]; do
  if portal_answers && [ "$SECONDS" -lt "$DEADLINE" ]; then
    echo "portal ready on $URL (pid $(cat /tmp/minbit-portal.pid))"
    exit 0
  fi
  [ "$(remaining)" -gt 0 ] && sleep 1
done
echo "portal did not answer on $URL within ${DEADLINE_SECONDS}s; last log lines:" >&2
tail -n 40 "$LOG" >&2
exit 1
