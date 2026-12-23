#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${1:-${ROOT_DIR}/dist/release}"
TARGET_DIR="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}"
BIN_ARTIFACT="daylog-server-linux-x86_64"
WEB_ARTIFACT="daylog-web-dist.tar.gz"

mkdir -p "${OUT_DIR}"

echo "==> Building daylog-server (release, SQLX_OFFLINE=true)..."
cd "${ROOT_DIR}"
env -u DATABASE_URL SQLX_OFFLINE=true cargo build --release -p daylog-server --bin daylog-server
cp "${TARGET_DIR}/release/daylog-server" "${OUT_DIR}/${BIN_ARTIFACT}"
chmod +x "${OUT_DIR}/${BIN_ARTIFACT}"

echo "==> Building web frontend (web/dist)..."
cd "${ROOT_DIR}/web"
if [ ! -d node_modules ]; then
  npm ci
fi
npm run build
tar -czf "${OUT_DIR}/${WEB_ARTIFACT}" -C "${ROOT_DIR}/web" dist

echo "==> Generating SHA256SUMS..."
cd "${OUT_DIR}"
sha256sum "${BIN_ARTIFACT}" "${WEB_ARTIFACT}" > SHA256SUMS
sha256sum -c SHA256SUMS

echo "==> Release artifacts ready in ${OUT_DIR}:"
ls -lh "${OUT_DIR}/${BIN_ARTIFACT}" "${OUT_DIR}/${WEB_ARTIFACT}" "${OUT_DIR}/SHA256SUMS"
