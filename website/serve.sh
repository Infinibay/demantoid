#!/usr/bin/env bash
set -euo pipefail

PORT="${1:-8080}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! [[ "$PORT" =~ ^[0-9]+$ ]] || [ "$PORT" -lt 1 ] || [ "$PORT" -gt 65535 ]; then
  echo "Usage: $0 [port]" >&2
  echo "Error: invalid port '$PORT' (must be an integer between 1 and 65535)." >&2
  exit 1
fi

echo "================================================================"
echo "  ◆ Demantoid — Official Interactive Documentation (EN / ES)"
echo "  URL:       http://localhost:${PORT}"
echo "  Directory: ${SCRIPT_DIR}"
echo "  Press Ctrl+C to stop the server."
echo "================================================================"

if command -v python3 >/dev/null 2>&1; then
  exec python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$SCRIPT_DIR"
elif command -v python >/dev/null 2>&1; then
  cd "$SCRIPT_DIR"
  exec python -m SimpleHTTPServer "$PORT"
elif command -v npx >/dev/null 2>&1; then
  exec npx --yes serve -l "tcp://127.0.0.1:${PORT}" "$SCRIPT_DIR"
elif command -v ruby >/dev/null 2>&1; then
  exec ruby -run -ehttpd "$SCRIPT_DIR" -b 127.0.0.1 -p"$PORT"
else
  echo "Could not find python3, python, npx, or ruby to start an HTTP server." >&2
  echo "You can also open the documentation directly in your browser:" >&2
  echo "  file://${SCRIPT_DIR}/index.html" >&2
  exit 1
fi
