#!/bin/bash
# Runs the API (localhost only) and Caddy in one container; exits when either stops so Render restarts it.
set -euo pipefail

BIND_ADDR=127.0.0.1:8080 elosung-api &
caddy run --config /etc/caddy/Caddyfile --adapter caddyfile &

trap 'kill -TERM $(jobs -p) 2>/dev/null; wait' TERM INT
wait -n
status=$?
kill -TERM $(jobs -p) 2>/dev/null || true
exit "$status"
