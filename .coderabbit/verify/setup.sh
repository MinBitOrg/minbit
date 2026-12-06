#!/usr/bin/env bash
# CodeRabbit Verify — setup script (runs with `bash -e` from the repository root).
# Installs Node.js 22 if needed, installs the portal's locked dependencies and builds it.
# Safe to run again in a sandbox that is already set up. Receives variables, never secrets.
set -euo pipefail

NODE_MAJOR="${NODE_MAJOR:-22}"

need_node() {
  ! command -v node >/dev/null 2>&1 || [ "$(node -p 'process.versions.node.split(".")[0]')" -lt "$NODE_MAJOR" ]
}

if need_node; then
  SUDO=""
  if [ "$(id -u)" -ne 0 ]; then SUDO="sudo"; fi
  if command -v apt-get >/dev/null 2>&1; then
    $SUDO apt-get update -y
    $SUDO apt-get install -y ca-certificates curl gnupg
    if [ -n "$SUDO" ]; then
      curl -fsSL "https://deb.nodesource.com/setup_${NODE_MAJOR}.x" | sudo -E bash -
    else
      curl -fsSL "https://deb.nodesource.com/setup_${NODE_MAJOR}.x" | bash -
    fi
    $SUDO apt-get install -y nodejs
  else
    echo "Node.js ${NODE_MAJOR}+ is required and apt-get is not available" >&2
    exit 1
  fi
fi
command -v curl >/dev/null 2>&1 || { echo "curl is required by the startup script" >&2; exit 1; }

echo "node $(node -v), npm $(npm -v)"
cd portal
npm ci --no-audit --no-fund
npm run build
