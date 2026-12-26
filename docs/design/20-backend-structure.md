# バックエンドの層構造とルート

全体の境界は [architecture.md](../architecture.md)、データの意味は [db-design.md](../db-design.md)、設計判断は [ADR 0001](../adr/0001-keep-axum-and-harden-api.md)・[ADR 0002](../adr/0002-separate-stock-master-and-caches.md) を参照する。
[Pages移行メモ](cloudflare-pages.md)・[Workers移行メモ](cloudflare-workers-backend.md) は移行当時の検討記録であり、本資料では移行手順・費用を繰り返さない。

## 層と責務

| 用語 | 意味 |
| --- | --- |
| HTTP・API | HTTP はブラウザとサーバーが要求・応答をやりとりする通信方式、API はプログラムから処理を呼ぶ窓口。 |
| DB・SQL・JSON | DB はデータベース、SQL はDBへの検索・更新の命令、JSON は項目名と値を組にしたデータ形式。 |
| Worker・Axum | Worker は Cloudflare 上でイベントを受けて動く実行単位。Axum は HTTP の行き先と入出力を扱う Rust のライブラリ。 |
| handler・service・extractor | handler は HTTP の入力を受けて応答を作る関数、service は業務処理と SQL を持つ関数群、extractor は handler の実行前に入力の取り出しや検証を行う部品。 |
| model・middleware・Hyperdrive | model は入力・出力・DB行などのデータ型、middleware は複数のルートに共通する前後処理。Hyperdrive は Worker の DB 接続を仲介する仕組み。 |

この図で分かること: HTTP と定期実行の入口がどこで分かれ、どの部品が業務処理・DB接続・データ型を担当するか。実線は呼び出し、点線は設定・型の利用を示す（主要な関係のみ）。

```mermaid
flowchart TD
    fetch["worker_entry::fetch"] --> router["Axum Router / middleware"]
    router --> extractors["extractors: 認証・JSON検証"]
    router --> handlers["handlers/v1: HTTP入出力"]
    extractors --> auth["services/auth: セッション検証"]
    handlers --> services["services: 検索・CSV・市場データ"]
    scheduled["worker_entry::scheduled"] --> services
    services --> db["db: クエリ実行・トランザクション"]
    auth --> db
    db --> driver["tokio-postgres / worker::Socket"]
    driver --> hyperdrive["Hyperdrive"]
    hyperdrive --> pg["PostgreSQL"]
    services --> upstream["Google / J-Quants / Yahoo / 投信情報API"]
    handlers -.-> models["models / shared: データ型"]
    services -.-> models
    state["AppState: Db・設定・クライアント"] -.-> handlers
    state -.-> extractors
    fetch -.-> state
    scheduled -.-> state
```

根拠:

- `backend/src/worker_entry.rs` の `fetch`・`scheduled`・`build_state`・`router`、`backend/src/state.rs` の `AppState`。
- `backend/src/extractors/auth.rs` の `from_request_parts`、`backend/src/extractors/validated_json.rs` の `from_request`。
- `backend/src/handlers/v1/dividends.rs` の `list`、`backend/src/handlers/v1/csv_import.rs` の `handle_import_csv`（serviceへの委譲）。
- `backend/src/services/domain/search.rs` の `search`、`backend/src/services/auth.rs` の `select_user_by_session`（SQL）。
- `backend/src/db/pool.rs` の `Db::from_hyperdrive`・`worker_db::connect`（HyperdriveとSocket）。
- 外部通信は `backend/src/services/` の `auth/google_worker.rs`（`exchange_code_for_id_token`）、`stock_price.rs`（`fetch_close_price`）、`fund_price.rs`（`fetch_fund_nav`）、`dividend_cache/persistence.rs`（`fetch_and_cache`）。

トランザクションは、複数のDB操作をまとめて確定または取り消す単位。Worker の `AppState.pool`（`Db`）は初回クエリ時に接続し、同一リクエスト内の通常クエリで共有する。トランザクションは混線を避けるため別接続を使う（`backend/src/db/pool.rs` の `WorkerDb::client`・`fresh_client`）。

この図は必ず全層を順に通るという意味ではない。たとえば認証 extractor は認証serviceを直接呼び、`/ready` は入口からDBへ直接問い合わせる。Repository（DB操作専用の抽象インターフェース）は設けず、SQLはservice内にある。

## ルートの振り分け

| 用語 | 意味 |
| --- | --- |
| ルート・レート制限 | ルートは HTTP のメソッドとパスの組み合わせ。レート制限は一定時間内の呼び出し数を制限する仕組みで、認証の有無とは別に設定される。 |
| binding | binding は、レート制限などの外部機能をWorkerから名前で参照するための設定。 |

図はルートの分類とレート制限を示す。v1 のメソッド・パスと入出力の正本は [OpenAPI](../openapi.json)。

```mermaid
flowchart LR
    router["worker_entry::router"] --> auth["auth_routes / RATE_LIMIT_AUTH"]
    router --> data["data_routes / RATE_LIMIT_DATA"]
    router --> csv["csv_upload_routes / RATE_LIMIT_CSV"]
    router --> stock["stock_search_routes / RATE_LIMIT_STOCK_SEARCH"]
    router --> probe["probe_routes / グループ別制限なし"]
    auth --> a["セッション・履歴・端末・通知・退会・Google OAuth"]
    data --> d["一覧・集計・削除・保有置換・CSV検証・配当推定・取込統計"]
    csv --> c["5種類のCSV確定取込"]
    stock --> s["未認証の銘柄検索"]
    probe --> p["health・ready・OpenAPI"]
```

`backend/src/handlers/v1.rs` の4グループを `backend/src/worker_entry.rs` の `router` が probe と結合する。`with_rate_limit` は binding 未設定時、本番では 503 を返し、開発時は制限を付けない。

## 未確認

- デプロイ済み環境のbinding・秘密値・DB接続先の実設定は確認していない。図はコードの接続経路までを示す。
- 実際の呼び出し数・遅延・同時実行数は計測していない。

## 文書との食い違い

- 移行メモ中の Fly.io・Neon・sqlx 等は冒頭で過去の記録と明示されているため、現行図へ転記しない。
- ADR 0001 の Context / Consequences には SQLx・Fly.io の記述が残る。現行の接続処理は `backend/src/db/pool.rs` の `worker_db::connect` で tokio-postgres を使う。
