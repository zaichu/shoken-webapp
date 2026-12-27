# データモデル

| 用語 | 意味 |
| --- | --- |
| DB | DBはデータを永続保存する場所。 |
| ER図 | ER図は、保存する表と表の関係を示す図。 |
| PK・FK | PK（主キー）は行を一意に識別する列、FK（外部キー）は別の表の行を参照する制約。 |
| UUID | UUIDは識別子に使う型で、値の例は載せない。 |
| varchar・text・citext・numeric・integer・date・timestamptz・bytea | 図の型は、`varchar`・`text` が文字列、`citext` が大小文字を区別せず比較する文字列、`numeric` が数値、`integer` が整数、`date` が日付、`timestamptz` がタイムゾーン付き日時、`bytea` がバイナリ列を意味する。 |
| CSV | CSVはカンマで項目を区切るファイル形式。 |
| 取引明細・保有残高 | 取引明細は取引・配当などの過去の事実、保有残高は現在の保有状態を表す。 |
| セッション・Cookie | セッションはログイン状態の識別用で、DBにはCookie（ブラウザが保持・送信する値）そのものではなく照合用のハッシュを保存する。 |
| ハッシュ | ハッシュは元の値から計算する照合用の値。 |
| マイグレーション | マイグレーションとは、DBの構造変更を順番に適用するSQLファイルのこと。 |

この資料は `0000`〜`0017` のマイグレーションを順番に適用した定義を対象とし、読みやすさのため列を絞っている。全列は [自動生成したDB資料](../db/README.md) を参照。
適用対象の登録は [backend/src/db/migrate.rs:15](../../backend/src/db/migrate.rs#L15) にある。

## 個人に属するデータ

この図で分かること: どの表がユーザーに属し、どの列で所有者を結ぶか。
`||--o{` は「子の1行には必ず親が1行、親の1行には子が0行以上」を意味する。線はすべて実際の外部キーで、ユーザー削除時は子も削除される。

```mermaid
erDiagram
    users ||--o{ sessions : user_id
    users ||--o{ dividends : user_id
    users ||--o{ domestic_stocks : user_id
    users ||--o{ mutualfunds : user_id
    users ||--o{ asset_balances : user_id
    users ||--o{ fund_balances : user_id
    users ||--o{ csv_import_history : user_id
    users {
        uuid id PK
    }
    sessions {
        uuid id PK
        uuid user_id FK
        bytea token_hash
        timestamptz expires_at
    }
    dividends {
        uuid id PK
        uuid user_id FK
        date settlement_date
        varchar security_code
    }
    domestic_stocks {
        uuid id PK
        uuid user_id FK
        date trade_date
        text content_hash
        integer occurrence_index
    }
    mutualfunds {
        uuid id PK
        uuid user_id FK
        date trade_date
        varchar fund_name
    }
    asset_balances {
        uuid id PK
        uuid user_id FK
        varchar security_code
        varchar account
    }
    fund_balances {
        uuid id PK
        uuid user_id FK
        varchar fund_name
        varchar account
    }
    csv_import_history {
        uuid user_id PK,FK
        text kind PK
        timestamptz last_imported_at
    }
```

根拠:

- [backend/migrations/0101_users_and_auth.sql:5](../../backend/migrations/0101_users_and_auth.sql#L5)、[backend/migrations/0101_users_and_auth.sql:30](../../backend/migrations/0101_users_and_auth.sql#L30)、[同:38](../../backend/migrations/0101_users_and_auth.sql#L38): ユーザーとセッションの列・制約。
- [backend/migrations/0102_transactions.sql:4](../../backend/migrations/0102_transactions.sql#L4)、[同:20](../../backend/migrations/0102_transactions.sql#L20): 配当明細と所有者。
- [backend/migrations/0102_transactions.sql:41](../../backend/migrations/0102_transactions.sql#L41)、[同:61](../../backend/migrations/0102_transactions.sql#L61): 国内株式取引と所有者。
- [backend/migrations/0102_transactions.sql:81](../../backend/migrations/0102_transactions.sql#L81)、[同:100](../../backend/migrations/0102_transactions.sql#L100): 投資信託取引と所有者。
- [backend/migrations/0104_holdings.sql:5](../../backend/migrations/0104_holdings.sql#L5)、[同:19](../../backend/migrations/0104_holdings.sql#L19)、[backend/migrations/0104_holdings.sql:17](../../backend/migrations/0104_holdings.sql#L17): 国内株式残高と後から追加された口座区分。
- [backend/migrations/0104_holdings.sql:67](../../backend/migrations/0104_holdings.sql#L67)、[同:88](../../backend/migrations/0104_holdings.sql#L88): 投資信託残高と所有者。
- [backend/migrations/0102_transactions.sql:120](../../backend/migrations/0102_transactions.sql#L120): ユーザー・CSV種類の複合主キーと所有者。

セッションのハッシュ計算・保存は [backend/src/services/auth.rs:28](../../backend/src/services/auth.rs#L28)、[同:153](../../backend/src/services/auth.rs#L153) を参照。

| 表 | 主な役割・1行の単位 |
| --- | --- |
| `users` | Google認証のユーザー |
| `sessions` | ユーザーに対応するログインセッションと有効期限 |
| `dividends` | 配当・分配金の受取明細 |
| `domestic_stocks` | 国内株式の売買明細。同内容の複数行は `content_hash` と `occurrence_index` で区別 |
| `mutualfunds` | 投資信託の取引明細 |
| `asset_balances` | ユーザー・銘柄コード・口座区分ごとの国内株式残高 |
| `fund_balances` | CSVで受け取った投資信託残高。ファンド名・口座・分配金コースなどを持つ |
| `csv_import_history` | ユーザー・CSV種類ごとの最終取り込み成功時刻。全取込の履歴一覧ではない |

`asset_balances` の一意性は [0104_holdings.sql:24](../../backend/migrations/0104_holdings.sql#L24) にある。`fund_balances` に同じ形の複合一意制約はないため、同じキー構造として扱わない。

## 全ユーザーで共有するデータ

マスタは参照の基礎となる一覧、キャッシュは外部から取得した値を再利用する保存領域。

この図で分かること: ユーザーIDを持たない共有表と、それぞれの主キー。
これらの表同士に外部キーはないため、ER図に関係線は描かない。銘柄コードが似ていても参照制約を意味しない。

```mermaid
erDiagram
    stock {
        varchar code PK
        citext name
        date date
    }
    security_prices {
        varchar security_code PK
        numeric current_price
        numeric prev_close
        date price_as_of
    }
    dividend_per_share_cache {
        varchar security_code PK
        numeric dividend_per_share
        varchar status
        timestamptz stale_at
    }
    market_data_provider_rate_control {
        varchar provider PK
        timestamptz next_available_at
    }
    fund_codes {
        text normalized_name PK
        varchar association_fund_cd
    }
    fund_prices {
        varchar association_fund_cd PK
        numeric nav
        date price_as_of
        text fetch_error
    }
```

根拠:

- [backend/migrations/0103_shared_masters_and_caches.sql:7](../../backend/migrations/0103_shared_masters_and_caches.sql#L7)、[backend/migrations/0103_shared_masters_and_caches.sql:27](../../backend/migrations/0103_shared_masters_and_caches.sql#L27): 銘柄マスタと共有株価。
- [backend/migrations/0103_shared_masters_and_caches.sql:336](../../backend/migrations/0103_shared_masters_and_caches.sql#L336)、[backend/migrations/0103_shared_masters_and_caches.sql:358](../../backend/migrations/0103_shared_masters_and_caches.sql#L358): 1株配当とAPI呼出間隔。
- [backend/migrations/0103_shared_masters_and_caches.sql:68](../../backend/migrations/0103_shared_masters_and_caches.sql#L68)、[同:313](../../backend/migrations/0103_shared_masters_and_caches.sql#L313)、[backend/migrations/0103_shared_masters_and_caches.sql:319](../../backend/migrations/0103_shared_masters_and_caches.sql#L319): ファンド名対応表、共有基準価額、取得失敗の列。

| 表 | 主な役割 |
| --- | --- |
| `stock` | J-Quantsから更新する上場銘柄マスタ |
| `security_prices` | Yahooから取得する銘柄ごとの株価・前日終値・基準日 |
| `dividend_per_share_cache` | J-Quantsから取得する1株配当と取得状態・再取得時刻 |
| `market_data_provider_rate_control` | 外部API提供元ごとの次回呼出可能時刻 |
| `fund_codes` | 正規化したファンド名から投信協会コードへの対応表 |
| `fund_prices` | 投信協会コードごとの共有基準価額と取得失敗情報 |

株価取得先は [backend/src/services/stock_price.rs:13](../../backend/src/services/stock_price.rs#L13)、配当の取得経路は [backend/src/worker_entry.rs:294](../../backend/src/worker_entry.rs#L294)、マスタ更新は [同:285](../../backend/src/worker_entry.rs#L285) を参照。
マスタと価格・配当キャッシュを分ける理由は [db-design.md](../db-design.md) と [ADR 0002](../adr/0002-separate-stock-master-and-caches.md) の説明に従う。

## 保存した値を画面用に組み合わせる

ビューは、表を組み合わせて読み取り時に結果を作るDBの仕組み。LEFT JOINは、右側の一致行がなくても左側の行を残す結合。

この図で分かること: 国内株式と投資信託で、どの表から画面用の値を作るか。
矢印は読み取りビューの参照関係であり、外部キーではない。

```mermaid
flowchart LR
    A["asset_balances / 個人のCSV値"] -->|保有行| AV["asset_balances_view"]
    S["security_prices / 共有株価"] -->|security_codeでLEFT JOIN| AV
    F["fund_balances / 個人のCSV値"] -->|保有行| FV["fund_balances_view"]
    C["fund_codes / 名前とコードの対応"] -->|正規化した名前でLEFT JOIN| FV
    P["fund_prices / 共有基準価額"] -->|投信協会コードでLEFT JOIN| FV
```

根拠:

- [0104_holdings.sql](../../backend/migrations/0104_holdings.sql) の `asset_balances_view` は銘柄コード、`fund_balances_view` は正規化したファンド名と投信協会コードで結合する。

国内株式は[残高ビュー](../../backend/migrations/0143_asset_balance_csv_price.sql)で共有終値の基準日とCSVの取込日（日本時間）を比べ、[現在値と前日比の採用元](../db-design.md)を決める。投資信託は共有値の基準日とCSVの取込時刻などで採用元を決め、`price_source`（採用元）と `nav_is_latest`（前日比を最新として表示できるか）も返す。
投資信託の評価額・損益の保存と再計算は [DB 設計の原則](../db-design.md#設計原則)を参照。

## 未確認

- 本番DBに適用済みのマイグレーションと実際の行数・内容。本資料はSQL定義の確認であり、実データの照会は行っていない。
- DB提供サービス側の権限・外部公開の実設定。SQL定義から本番設定を推測しない。

## 文書との食い違い

- [DB 設計](../db-design.md)の主なテーブル一覧にない投資信託関連の表・ビューと `csv_import_history` も図に含めた。
