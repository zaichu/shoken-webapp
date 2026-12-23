#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BACKEND_DIR="$ROOT_DIR/backend"
FRONTEND_DIR="$ROOT_DIR/frontend"

# 03001 のような先頭ゼロ付き表記を 3001 と同一ポートとして扱うため 10 進数に揃える
BACKEND_PORT="${BACKEND_PORT:-}"
if [[ -z "${BACKEND_PORT}" && "${BACKEND_URL:-}" =~ :([0-9]+)(/|$) ]]; then
  BACKEND_PORT="${BASH_REMATCH[1]}"
fi
BACKEND_PORT="${BACKEND_PORT:-8787}"
if [[ "${BACKEND_PORT}" =~ ^[0-9]+$ ]]; then BACKEND_PORT=$((10#${BACKEND_PORT})); fi
BACKEND_URL="${BACKEND_URL:-http://127.0.0.1:${BACKEND_PORT}}"
FRONTEND_PORT="${FRONTEND_PORT:-}"
if [[ -z "${FRONTEND_PORT}" && "${FRONTEND_URL:-}" =~ :([0-9]+)(/|$) ]]; then
  FRONTEND_PORT="${BASH_REMATCH[1]}"
fi
FRONTEND_PORT="${FRONTEND_PORT:-8081}"
if [[ "${FRONTEND_PORT}" =~ ^[0-9]+$ ]]; then FRONTEND_PORT=$((10#${FRONTEND_PORT})); fi
FRONTEND_URL="${FRONTEND_URL:-http://127.0.0.1:${FRONTEND_PORT}}"

# PORT と URL を両方明示してポートが食い違うと、待機・プロキシが別サーバーへ向くので拒否する
if [[ "${BACKEND_URL}" =~ :([0-9]+)(/|$) ]] && [[ "$((10#${BASH_REMATCH[1]}))" != "${BACKEND_PORT}" ]]; then
  echo "ERROR: BACKEND_PORT (${BACKEND_PORT}) and BACKEND_URL port (${BASH_REMATCH[1]}) disagree." >&2
  exit 2
fi
if [[ "${FRONTEND_URL}" =~ :([0-9]+)(/|$) ]] && [[ "$((10#${BASH_REMATCH[1]}))" != "${FRONTEND_PORT}" ]]; then
  echo "ERROR: FRONTEND_PORT (${FRONTEND_PORT}) and FRONTEND_URL port (${BASH_REMATCH[1]}) disagree." >&2
  exit 2
fi

CORS_ORIGINS="${CORS_ORIGINS:-http://localhost:${FRONTEND_PORT},${FRONTEND_URL}}"

# PID/ログファイルはチェックアウトとポートごとに分ける。同じ /tmp 既定を複数
# worktree で共有すると後発の起動が先発の PID を上書きし、停止対象を取り違える。
scoped_pid_tag() {
  local base="worktree"
  local hash="0"
  base="$(basename "${ROOT_DIR}")"
  hash="$(printf '%s' "${ROOT_DIR}" | cksum 2>/dev/null | cut -d' ' -f1)"
  if [[ -z "${hash}" ]]; then
    hash="0"
  fi
  printf '%s-%s' "${base}" "${hash}"
}
_SCOPED_TAG="$(scoped_pid_tag)"

BACKEND_LOG="${BACKEND_LOG:-/tmp/shoken-backend-dev-${_SCOPED_TAG}-${BACKEND_PORT}.log}"
FRONTEND_LOG="${FRONTEND_LOG:-/tmp/shoken-frontend-dev-${_SCOPED_TAG}-${FRONTEND_PORT}.log}"
DB_LOG="${DB_LOG:-/tmp/shoken-db-up-${_SCOPED_TAG}.log}"

: "${BACKEND_PID_FILE:=/tmp/shoken-backend-dev-${_SCOPED_TAG}-${BACKEND_PORT}.pid}"
: "${FRONTEND_PID_FILE:=/tmp/shoken-frontend-dev-${_SCOPED_TAG}-${FRONTEND_PORT}.pid}"

# PID の使い回しで別プロセスを止めないよう、起動時刻も一緒に記録する
write_pid_file() {
  local file="$1"
  local pid="$2"
  local started=""
  started="$(ps -p "${pid}" -o lstart= 2>/dev/null | sed 's/^ *//')"
  if [[ -n "${started}" ]]; then
    printf '%s\n%s\n' "${pid}" "${started}" > "${file}"
  else
    printf '%s\n' "${pid}" > "${file}"
  fi
}

BACK_PID=""
FRONT_PID=""
TRUNK_TMP_CONFIG=""

cleanup() {
  if [[ -n "${FRONT_PID}" ]] && kill -0 "${FRONT_PID}" >/dev/null 2>&1; then
    kill "${FRONT_PID}" >/dev/null 2>&1 || true
  fi
  if [[ -n "${BACK_PID}" ]] && kill -0 "${BACK_PID}" >/dev/null 2>&1; then
    kill "${BACK_PID}" >/dev/null 2>&1 || true
  fi
  if [[ -n "${TRUNK_TMP_CONFIG}" ]]; then
    rm -f "${TRUNK_TMP_CONFIG}"
  fi
  rm -f "${BACKEND_PID_FILE}" "${FRONTEND_PID_FILE}"
}

trap cleanup EXIT
trap 'exit 130' INT TERM

wait_for_http_ok() {
  local url="$1"
  local label="$2"
  local retries="${3:-120}"
  local interval_sec="${4:-0.5}"

  for i in $(seq 1 "${retries}"); do
    if curl -sSf "${url}" >/dev/null 2>&1; then
      return 0
    fi
    sleep "${interval_sec}"
  done

  echo "${label} did not become ready: ${url}" >&2
  return 1
}

echo "1/3 Starting local PostgreSQL..."
(cd "${BACKEND_DIR}" && make db-up >"${DB_LOG}" 2>&1)

for i in $(seq 1 120); do
  if (cd "${BACKEND_DIR}" && docker compose -f docker-compose.yml exec -T postgres pg_isready -h 127.0.0.1 -U user -d shoken_db >/dev/null 2>&1); then
    break
  fi
  sleep 0.5
  if [[ "${i}" -eq 120 ]]; then
    echo "Local DB did not become ready." >&2
    tail -n 80 "${DB_LOG}" >&2 || true
    exit 1
  fi
done

# wrangler dev は起動時に migration を実行しない。空の新規 DB でも /ready が
# 通ってしまうため、backend 起動前にここで適用する
(cd "${BACKEND_DIR}" && make migrate-local >>"${DB_LOG}" 2>&1)

echo "2/3 Starting backend (wrangler dev)..."
(
  cd "${BACKEND_DIR}"
  # make 経由だと台帳に残る PID が make になり実サーバーを止められない。
  # exec でシェルプロセスごと置き換え、台帳 PID が実サーバーを指すようにする。
  # 設定値は .dev.vars / wrangler.toml [env.dev.vars] が正本。--var はその上書き。
  exec npx wrangler dev --env dev \
    --port "${BACKEND_PORT}" \
    --var "BACKEND_URL:${BACKEND_URL}" \
    --var "FRONTEND_URL:${FRONTEND_URL}" \
    --var "CORS_ORIGINS:${CORS_ORIGINS}" \
    >"${BACKEND_LOG}" 2>&1
) &
BACK_PID=$!
write_pid_file "${BACKEND_PID_FILE}" "${BACK_PID}"

# /health はプロセスの生存確認だけなので、DB・マイグレーション完了を表す /ready を待つ。
# 初回は worker-build --release が走るため待ち時間を長めに取る
if ! wait_for_http_ok "${BACKEND_URL}/ready" "Backend" 360 1; then
  tail -n 80 "${BACKEND_LOG}" >&2 || true
  cleanup
  exit 1
fi

echo "3/3 Starting frontend..."
TRUNK_CONFIG="${FRONTEND_DIR}/Trunk.toml"
# trunk の proxy backend は Trunk.toml に 8787 固定なので、BACKEND_URL 上書き時は
# proxy だけ差し替えた一時設定で serve する(--proxy-backend 追加は上書きでなく二重登録になる)
if [[ "${BACKEND_URL}" != "http://127.0.0.1:8787" ]]; then
  TRUNK_TMP_CONFIG="$(mktemp "${FRONTEND_DIR}/Trunk.local.XXXXXX.toml")"
  sed 's|backend = "http://127\.0\.0\.1:8787/api/"|backend = "'"${BACKEND_URL%/}"'/api/"|' \
    "${FRONTEND_DIR}/Trunk.toml" > "${TRUNK_TMP_CONFIG}"
  TRUNK_CONFIG="${TRUNK_TMP_CONFIG}"
fi
(
  cd "${FRONTEND_DIR}"
  exec trunk serve --config "${TRUNK_CONFIG}" --port "${FRONTEND_PORT}" --no-autoreload >"${FRONTEND_LOG}" 2>&1
) &
FRONT_PID=$!
write_pid_file "${FRONTEND_PID_FILE}" "${FRONT_PID}"

if ! wait_for_http_ok "${FRONTEND_URL}/" "Frontend" 240 0.5; then
  tail -n 80 "${FRONTEND_LOG}" >&2 || true
  cleanup
  exit 1
fi

echo "Ready:"
echo "  DB       : postgres://user:password@localhost:5432/shoken_db"
echo "  Backend  : ${BACKEND_URL}"
echo "  Frontend : ${FRONTEND_URL}"
echo
echo "Logs:"
echo "  ${DB_LOG}"
echo "  ${BACKEND_LOG}"
echo "  ${FRONTEND_LOG}"
echo
echo "Press Ctrl+C to stop backend/frontend."

wait -n "${BACK_PID}" "${FRONT_PID}" || true
echo "One of the app servers exited. Stopping the remaining process..." >&2
