#!/usr/bin/env bash
# wrangler dev 上の Worker で、配当キャッシュのエンキュー→cron 消化を検証する。
# 前提: docker compose up -d(postgres) と backend/.dev.vars(GOOGLE_*/JQUANTS_API_KEY)
#
# JQUANTS_BASE_URL を --var でモックへ差し替え、
# セッション付き POST -> pending 行投入 -> /cdn-cgi/local/scheduled で消化、
# まで実 Worker で通す。
set -euo pipefail

BACKEND_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$BACKEND_DIR"
source scripts/test-worker-common.sh

MOCK_PORT="${MOCK_PORT:-8789}"
TMP="$(mktemp -d)"
MOCK_LOG="$TMP/mock.log"
WRANGLER_LOG="$TMP/wrangler.log"
JAR="$TMP/cookies.txt"
BODY="$TMP/body.json"
MOCK_PID=""

cleanup() {
  [[ -n "$MOCK_PID" ]] && kill "$MOCK_PID" 2>/dev/null || true
  stop_wrangler
}
trap cleanup EXIT

python3 scripts/mock_jquants.py "$MOCK_PORT" "$MOCK_LOG" &
MOCK_PID=$!
start_wrangler \
  --var "JQUANTS_BASE_URL:http://127.0.0.1:$MOCK_PORT/v2/fins/summary" \
  --var "JQUANTS_MASTER_BASE_URL:http://127.0.0.1:$MOCK_PORT/v2/equities/master"
wait_for_worker || fail "Worker が起動しませんでした"

# 0. セッションを直接投入(認証済みリクエスト用)
read -r USER_ID TOKEN HASH < <(generate_test_session)
psql "DELETE FROM dividend_per_share_cache WHERE security_code IN ('9904','9999')" >/dev/null
# 再実行冪等化: テストユーザーを消すとセッションは ON DELETE CASCADE で連鎖削除される
psql "DELETE FROM users WHERE google_id='cron-test'" >/dev/null
psql "INSERT INTO users (id, google_id, email) VALUES ('$USER_ID', 'cron-test', 'cron-test@example.com')" >/dev/null
psql "INSERT INTO sessions (user_id, token_hash) VALUES ('$USER_ID', decode('$HASH','hex'))" >/dev/null
echo "0. テストユーザー+セッション投入: OK"

# 0b. 銘柄マスタの初期投入経路(表が空なら週次ゲートに関わらず実行)を検証するため空にする
psql "DELETE FROM stock" >/dev/null
psql "DELETE FROM market_data_provider_rate_control WHERE provider='jquants-equities-master'" >/dev/null

# 1. エンキュー経路: 認証済み POST で pending 行が積まれること
STATUS=$(curl -s -b "$JAR" -c "$JAR" -o "$BODY" -w "%{http_code}" \
  -X POST "http://127.0.0.1:$WORKER_PORT/api/v1/dividend-per-share-estimates" \
  -H "content-type: application/json" \
  -H "Cookie: __Host-session_token=$TOKEN" \
  -d '{"security_codes":["9904"]}')
[[ "$STATUS" == "200" ]] || { cat "$WRANGLER_LOG" >&2; fail "batch POST が $STATUS: $(cat "$BODY")"; }
grep -q '"status":"pending"' "$BODY" || fail "レスポンスが pending でない: $(cat "$BODY")"
ROW=$(psql "SELECT status FROM dividend_per_share_cache WHERE security_code='9904'")
[[ "$ROW" == "pending" ]] || fail "9904 行が pending でない: $ROW"
echo "1. POST -> 200 + pending 行投入: OK"

# 2. scheduled イベントを手動発火して消化を確認する(12秒スロットのため待ち得る)
curl -sf -X POST "http://127.0.0.1:$WORKER_PORT/cdn-cgi/local/scheduled?cron=*+*+*+*+*" \
  || fail "scheduled の発火に失敗"
echo "2. scheduled 発火: OK(消化をポーリング)"

for _ in $(seq 1 60); do
  ROW=$(psql "SELECT status, dividend_per_share FROM dividend_per_share_cache WHERE security_code='9904'")
  [[ "$ROW" == ok* ]] && break
  sleep 1
done
STATUS_VAL="${ROW%%|*}"
DPS_VAL="${ROW#*|}"
[[ "$STATUS_VAL" == "ok" ]] || { cat "$WRANGLER_LOG" >&2; fail "9904 が消化されない: $ROW"; }
[[ "$DPS_VAL" == "45.25" ]] || fail "dividend_per_share が想定外: $DPS_VAL"
grep -q "GET /v2/fins/summary?code=9904" "$MOCK_LOG" || fail "モックが fins/summary を受けていない"
grep -q "api_key=test-jquants-key" "$MOCK_LOG" || fail "x-api-key が送られていない"
echo "3. cron 消化 -> status=ok, dividend_per_share=45.25: OK"

# 3b. 429 -> error + cooldown(未来 stale_at)行になること
psql "INSERT INTO dividend_per_share_cache (security_code, status, provider, updated_at)
      VALUES ('9999','pending','jquants',NOW())
      ON CONFLICT (security_code) DO UPDATE SET status='pending', stale_at=NULL, updated_at=NOW()" \
  >/dev/null
psql "DELETE FROM market_data_provider_rate_control WHERE provider='jquants'" >/dev/null
curl -sf -X POST "http://127.0.0.1:$WORKER_PORT/cdn-cgi/local/scheduled?cron=*+*+*+*+*" \
  || fail "2回目の scheduled 発火に失敗"
for _ in $(seq 1 30); do
  ROW=$(psql "SELECT status, stale_at > NOW() FROM dividend_per_share_cache WHERE security_code='9999'")
  [[ "$ROW" == "error|t" ]] && break
  sleep 1
done
[[ "$ROW" == "error|t" ]] || { cat "$WRANGLER_LOG" >&2; fail "9999 が 429->cooldown error にならない: $ROW"; }
echo "3b. 429 -> error + cooldown 行: OK"

# 3c. 同じ scheduled 発火で銘柄マスタが equities/master から取り込まれること
# (モックは3件返すが、末尾5の優先株は除外され普通株2件が入るはず)
for _ in $(seq 1 30); do
  ROW=$(psql "SELECT COUNT(*) FROM stock")
  [[ "$ROW" == "2" ]] && break
  sleep 1
done
[[ "$ROW" == "2" ]] || { cat "$WRANGLER_LOG" >&2; fail "stock の件数が想定外: $ROW"; }
BAD=$(psql "SELECT code FROM stock WHERE code NOT IN ('9931','9932')")
[[ -z "$BAD" ]] || fail "優先株・4桁衝突行が残っている: $BAD"
grep -q "GET /v2/equities/master" "$MOCK_LOG" || fail "モックが equities/master を受けていない"
echo "3c. equities/master -> stock 2件(末尾5除外): OK"

printf '%s' '{"error":"mock-master-error-body"}' > "$MOCK_LOG.master-error"
psql "DELETE FROM market_data_provider_rate_control WHERE provider='jquants-equities-master'" >/dev/null
curl -sf -X POST "http://127.0.0.1:$WORKER_PORT/cdn-cgi/local/scheduled?cron=*+*+*+*+*" \
  || fail "銘柄マスタ更新エラーの発火に失敗"
for _ in $(seq 1 30); do
  grep -q '銘柄マスタ更新.*500' "$WRANGLER_LOG" && break
  sleep 1
done
grep -q '銘柄マスタ更新.*500' "$WRANGLER_LOG" || fail "銘柄マスタ更新のHTTPステータスがログにない"
if grep -q 'mock-master-error-body' "$WRANGLER_LOG"; then
  fail "銘柄マスタ更新のエラー本文がログに含まれている"
fi
echo "3d. 銘柄マスタ更新の失敗ログにステータスが残り、応答本文は含まれない: OK"

echo "PASS: エンキュー->cron消化->cooldown + 銘柄マスタ取り込みが実 Worker 上で完走した"
