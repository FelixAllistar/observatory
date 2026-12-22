#!/usr/bin/env bash
set -euo pipefail

# PufferTel Quick Tunnel Wrapper (Cloudflare TryCloudflare)
# Starts or wraps puffer_tel_server on 127.0.0.1:<port> and exposes it over
# an ephemeral HTTPS quick tunnel with a fresh 128-bit read token.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEFAULT_SERVER_BIN="$(cd "${SCRIPT_DIR}/.." && pwd)/puffer_tel_server"

PORT="${PUF_PORT:-8420}"
HOST="127.0.0.1"
READ_TOKEN="${PUF_READ_TOKEN:-}"
ADMIN_TOKEN="${PUF_ADMIN_TOKEN:-}"
SERVER_BIN="${PUF_SERVER_BIN:-${DEFAULT_SERVER_BIN}}"
ATTACH=0
INSTALL_CF=0
EXTRA_ARGS=()

usage() {
  cat <<'EOF'
Usage: share.sh [options] [-- <extra puffer_tel_server args>]

Options:
  --port <N>               Local port to bind/tunnel (default: 8420)
  --read-token <hex>       Read-only token (auto-generated 128-bit hex if omitted)
  --admin-token <hex>      Admin token kept local (auto-generated if omitted)
  --server-bin <path>      Path to puffer_tel_server binary
  --attach                 Do not launch server; tunnel existing 127.0.0.1:<port>
  --install-cloudflared    Download cloudflared binary into ~/.local/bin/cloudflared
  -h, --help               Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)
      PORT="$2"
      shift 2
      ;;
    --read-token)
      READ_TOKEN="$2"
      shift 2
      ;;
    --admin-token)
      ADMIN_TOKEN="$2"
      shift 2
      ;;
    --server-bin)
      SERVER_BIN="$2"
      shift 2
      ;;
    --attach)
      ATTACH=1
      shift
      ;;
    --install-cloudflared)
      INSTALL_CF=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      EXTRA_ARGS=("$@")
      break
      ;;
    *)
      echo "Error: unknown option '$1'" >&2
      usage >&2
      exit 1
      ;;
  esac
done

gen_hex_128() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex 16
  elif command -v python3 >/dev/null 2>&1; then
    python3 -c 'import secrets; print(secrets.token_hex(16))'
  else
    od -An -N16 -tx1 /dev/urandom | tr -d ' \n'
    echo
  fi
}

find_cloudflared() {
  if command -v cloudflared >/dev/null 2>&1; then
    command -v cloudflared
    return 0
  fi
  if [[ -x "${HOME}/.local/bin/cloudflared" ]]; then
    echo "${HOME}/.local/bin/cloudflared"
    return 0
  fi
  return 1
}

install_cloudflared() {
  local arch url dest_dir dest
  arch="$(uname -m)"
  case "${arch}" in
    x86_64|amd64) url="https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64" ;;
    aarch64|arm64) url="https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64" ;;
    *)
      echo "Error: unsupported architecture '${arch}' for automatic cloudflared download." >&2
      exit 1
      ;;
  esac
  dest_dir="${HOME}/.local/bin"
  dest="${dest_dir}/cloudflared"
  mkdir -p "${dest_dir}"
  echo "Downloading cloudflared (${arch}) to ${dest}..."
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "${url}" -o "${dest}"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "${dest}" "${url}"
  else
    echo "Error: curl or wget is required to download cloudflared." >&2
    exit 1
  fi
  chmod +x "${dest}"
  echo "Installed ${dest}"
}

print_qr() {
  local url="$1"
  if command -v qrencode >/dev/null 2>&1; then
    echo ""
    qrencode -t ANSIUTF8 "${url}" || true
  elif command -v python3 >/dev/null 2>&1 && python3 -c "import qrcode" >/dev/null 2>&1; then
    echo ""
    python3 - "${url}" <<'PY'
import sys, qrcode
qr = qrcode.QRCode(border=1)
qr.add_data(sys.argv[1])
qr.make(fit=True)
qr.print_ascii(invert=True)
PY
  else
    echo "(QR tip: install 'qrencode' or 'pip install qrcode' to render an ASCII QR code.)"
  fi
}

if [[ "${INSTALL_CF}" -eq 1 ]]; then
  install_cloudflared
  if [[ "${ATTACH}" -eq 0 && ! -x "${SERVER_BIN}" ]]; then
    exit 0
  fi
fi

if ! CF_BIN="$(find_cloudflared)"; then
  cat >&2 <<'EOF'
Error: cloudflared is not installed or not in PATH / ~/.local/bin.

Install options:
  1. Re-run with:   ./share.sh --install-cloudflared
  2. Or manually:   mkdir -p ~/.local/bin && \
                    curl -fsSL https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64 \
                      -o ~/.local/bin/cloudflared && chmod +x ~/.local/bin/cloudflared
EOF
  exit 1
fi

if [[ -z "${READ_TOKEN}" ]]; then
  READ_TOKEN="$(gen_hex_128)"
fi
if [[ -z "${ADMIN_TOKEN}" ]]; then
  ADMIN_TOKEN="$(gen_hex_128)"
fi

SERVER_PID=""
CF_PID=""
CF_LOG="$(mktemp -t puffer_cf_XXXXXX.log)"

cleanup() {
  local rc=$?
  trap - EXIT INT TERM
  if [[ -n "${CF_PID}" ]] && kill -0 "${CF_PID}" 2>/dev/null; then
    kill "${CF_PID}" 2>/dev/null || true
    wait "${CF_PID}" 2>/dev/null || true
  fi
  if [[ -n "${SERVER_PID}" ]] && kill -0 "${SERVER_PID}" 2>/dev/null; then
    kill "${SERVER_PID}" 2>/dev/null || true
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
  rm -f "${CF_LOG}"
  exit "${rc}"
}
trap cleanup EXIT INT TERM

if [[ "${ATTACH}" -eq 0 ]]; then
  if [[ ! -x "${SERVER_BIN}" ]]; then
    echo "Error: server binary not found or not executable: ${SERVER_BIN}" >&2
    echo "Build it first or pass --server-bin / --attach." >&2
    exit 1
  fi
  echo "Starting puffer_tel_server on http://${HOST}:${PORT} ..."
  PUF_READ_TOKEN="${READ_TOKEN}" PUF_ADMIN_TOKEN="${ADMIN_TOKEN}" \
    "${SERVER_BIN}" \
    --host "${HOST}" \
    --port "${PORT}" \
    --read-token "${READ_TOKEN}" \
    --admin-token "${ADMIN_TOKEN}" \
    --share \
    "${EXTRA_ARGS[@]}" &
  SERVER_PID=$!
  sleep 0.5
  if ! kill -0 "${SERVER_PID}" 2>/dev/null; then
    echo "Error: puffer_tel_server exited prematurely." >&2
    exit 1
  fi
else
  echo "Attaching quick tunnel to existing server at http://${HOST}:${PORT} ..."
fi

echo "Starting Cloudflare Quick Tunnel..."
"${CF_BIN}" tunnel --no-autoupdate --url "http://${HOST}:${PORT}" >"${CF_LOG}" 2>&1 &
CF_PID=$!

TUNNEL_URL=""
for _ in $(seq 1 60); do
  if ! kill -0 "${CF_PID}" 2>/dev/null; then
    echo "Error: cloudflared exited unexpectedly. Log:" >&2
    cat "${CF_LOG}" >&2
    exit 1
  fi
  if [[ -s "${CF_LOG}" ]]; then
    TUNNEL_URL="$(grep -Eo 'https://[a-zA-Z0-9-]+\.trycloudflare\.com' "${CF_LOG}" | head -n1 || true)"
    if [[ -n "${TUNNEL_URL}" ]]; then
      break
    fi
  fi
  sleep 0.5
done

if [[ -z "${TUNNEL_URL}" ]]; then
  echo "Error: timed out waiting for trycloudflare.com URL. Log:" >&2
  cat "${CF_LOG}" >&2
  exit 1
fi

SHARE_URL="${TUNNEL_URL}/auth/login?token=${READ_TOKEN}"

cat <<EOF

========================================================================
  PufferTel Quick Tunnel Ready
========================================================================
  Share Link (read-only):  ${SHARE_URL}
  Local Server:            http://${HOST}:${PORT}
  Local Admin Token:       ${ADMIN_TOKEN}

  SECURITY WARNING:
  - The trycloudflare.com URL is publicly reachable.
  - Anyone with the share link above gets READ access to telemetry.
  - The admin token above is NOT included in the share URL — keep it local.
  - Quick tunnel URLs rotate on restart and throttle large binary pulls;
    store bulk checkpoint weights in Cloudflare R2 or use Tailscale.
========================================================================
EOF

print_qr "${SHARE_URL}"
echo ""
echo "Press Ctrl+C to stop tunnel and server."

# Wait until either child process exits.
while true; do
  if ! kill -0 "${CF_PID}" 2>/dev/null; then
    echo "cloudflared stopped."
    break
  fi
  if [[ -n "${SERVER_PID}" ]] && ! kill -0 "${SERVER_PID}" 2>/dev/null; then
    echo "puffer_tel_server stopped."
    break
  fi
  sleep 1
done
