#!/usr/bin/env bash
set -euo pipefail

PORT="${1:-8080}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! [[ "$PORT" =~ ^[0-9]+$ ]] || [ "$PORT" -lt 1 ] || [ "$PORT" -gt 65535 ]; then
  echo "Uso: $0 [puerto]" >&2
  echo "Error: puerto inválido '$PORT' (debe ser un entero entre 1 y 65535)." >&2
  exit 1
fi

echo "================================================================"
echo "  ◆ Demantoid — Tutorial Oficial y Documentación"
echo "  URL:       http://localhost:${PORT}"
echo "  Directorio: ${SCRIPT_DIR}"
echo "  Pulsa Ctrl+C para detener el servidor."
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
  echo "No se encontró python3, python, npx ni ruby para iniciar un servidor HTTP." >&2
  echo "También puedes abrir directamente en tu navegador:" >&2
  echo "  file://${SCRIPT_DIR}/index.html" >&2
  exit 1
fi
