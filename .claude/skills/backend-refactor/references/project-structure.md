# Backend Project Structure (shoken-webapp)

Refactor 時に「どこに何を置くか」を迷わないための、backend crate の簡易マップ。

## Entry Points

- `backend/src/worker_entry.rs`
- Cloudflare Workers の fetch/scheduled イベントハンドラ。`worker::Env` から設定を解決し、`AppState` 作成とルーティングを行う

- `backend/src/lib.rs`
- re-export の集約（他 crate やテストから参照されることがある）

- `backend/src/bin/*`（ホスト実行専用）
- `migrate`: DB マイグレーション適用、`generate_openapi`: `docs/openapi.json` 生成

## Cross-Cutting

- `backend/src/state.rs`
- `AppState { pool, secrets, ... }` と `Secrets`。`pool` は `Db`（wasm は Hyperdrive、ホストは直接接続）

- `backend/src/errors.rs`
- `ApiError` と JSON エラー契約
- 本番環境で詳細を出しすぎないガード（`is_production()`）を持つ

- `backend/src/middleware.rs`
- `validate_origin` など

- `backend/src/config.rs`
- Worker vars 由来の設定、CORS、`BACKEND_URL` 等

- `backend/src/db.rs`
- DB アクセス層（wasm は Hyperdrive、ホストは migrate/テスト用の直接接続）

## Feature Modules

- `backend/src/handlers/*`
- HTTP ハンドラ。入力抽出/認証/バリデーションを行い、service を呼ぶ

- `backend/src/services/*`
- ビジネスロジックと外部 API 呼び出し（例: OAuth/J-Quants）

- `backend/src/models/*`
- DB row（`FromRow`）や request/response DTO（`Validate`）を置く

- `backend/src/extractors/*`
- axum extractor（例: `AuthenticatedUser`, `ValidatedJson<T>`）

## Module Registries

新規ファイル追加/分割/移動時に更新する。

- `backend/src/handlers.rs`
- `backend/src/services.rs`
- `backend/src/models.rs`
- `backend/src/extractors.rs`

## Routes

v1 の経路一覧と契約は [OpenAPI](../../../../docs/openapi.json)、分類とレート制限は[ルートの振り分け](../../../../docs/design/20-backend-structure.md#ルートの振り分け)を参照。

## Invariants To Preserve (Unless Requested)

- API のパスと JSON 形
- `ApiError` のレスポンス形式（`errors.rs`）
- セッション Cookie `__Host-session_token`（7日間）と端末識別用 Cookie `device_id`（365日間）
