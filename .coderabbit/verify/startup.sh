#!/usr/bin/env bash
# CodeRabbit Verify — startup script (runs with `bash -e` from the repository root).
# Serves the built portal (setup.sh must have run) in the background and waits until it answers.
set -euo pipefail

PORT="${PORT:-8080}"
LOG="${PORTAL_LOG:-/tmp/minbit-portal.log}"
URL="http://127.0.0.1:${PORT}/"

if curl -fsS -o /dev/null "$URL" 2>/dev/null; then
  echo "portal already serving on $URL"
  exit 0
fi

cd portal
[ -f dist/index.html ] || npm run build
nohup npx --no-install vite preview --host 0.0.0.0 --port "$PORT" --strictPort >"$LOG" 2>&1 &
echo $! > /tmp/minbit-portal.pid

for _ in $(seq 1 60); do
  if curl -fsS "$URL" 2>/dev/null | grep -q '<div id="root">'; then
    echo "portal ready on $URL (pid $(cat /tmp/minbit-portal.pid))"
    exit 0
  fi
  sleep 1
done
echo "portal did not answer on $URL within 60s; last log lines:" >&2
tail -n 40 "$LOG" >&2
exit 1
