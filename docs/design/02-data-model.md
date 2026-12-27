# データモデル

利用者ごとに保存するデータと、全員で共有する市場データを分けている。
どの表に何が入るかを以下に示す。表を分ける理由と残高の計算方法は [DB 設計](../db-design.md) にまとめた。

| 用語 | 意味 |
| --- | --- |
| 主キー | 表の中で1行を特定する列または列の組み合わせ |
| 外部キー | 別の表の行を参照する制約 |
| ビュー | 表を読み出すときに値を組み合わせて結果を返す仕組み |

## 個人に属するデータ

[外部キーの一覧と ER 図](../db/README.md#relations)の各線は、子の表の `user_id` から `users.id` への参照を表す。
1人の利用者に対して各表の行は0件以上あり、利用者を削除すると対応する行も削除される。

| 表 | 1行に保存するもの |
| --- | --- |
| [users](../db/public.users.md) | Google 認証の利用者と通知設定、最終ログイン日時、休眠警告日時 |
| [sessions](../db/public.sessions.md) | ログインセッションのトークンのハッシュ、有効期限、最終利用日時 |
| [login_events](../db/public.login_events.md) | ログインの結果と端末・地域の情報 |
| [admin_login_views](../db/public.admin_login_views.md) | ログイン一覧を閲覧した管理者と閲覧日時 |
| [login_notify_tokens](../db/public.login_notify_tokens.md) | 通知メールから全端末をログアウトする使い捨てトークンのハッシュと利用状況 |
| [operation_logs](../db/public.operation_logs.md) | 操作の種類、対象、影響した件数と日時 |
| [dividends](../db/public.dividends.md) | 配当・分配金の受取明細 |
| [domestic_stocks](../db/public.domestic_stocks.md) | 国内株式の売買明細 |
| [mutualfunds](../db/public.mutualfunds.md) | 投資信託の取引明細 |
| [asset_balances](../db/public.asset_balances.md) | 銘柄コード・口座区分ごとの国内株式残高 |
| [fund_balances](../db/public.fund_balances.md) | ファンド名・口座・分配金コースなどを含む投資信託の残高明細 |
| [csv_import_history](../db/public.csv_import_history.md) | CSV 種類ごとの最終取込成功日時。同じ種類の取込に成功するたびに更新する |

## 全ユーザーで共有するデータ

共有表は `user_id` を持たず、共有表同士の外部キーもない。

| 表 | 主キー | 保存するもの |
| --- | --- | --- |
| [stock](../db/public.stock.md) | `code` | 上場銘柄の名称・市場区分・業種など |
| [security_prices](../db/public.security_prices.md) | `security_code` | 株価・前日終値・基準日と直近の分割・併合の日付と比率 |
| [dividend_per_share_cache](../db/public.dividend_per_share_cache.md) | `security_code` | 1株配当、中間・期末の内訳、取得状態と再取得時刻 |
| [fund_codes](../db/public.fund_codes.md) | `normalized_name` | 正規化したファンド名に対応する投信協会コードと元の名称 |
| [fund_prices](../db/public.fund_prices.md) | `association_fund_cd` | 基準価額・前日比・基準日と取得失敗情報 |
| [market_data_provider_rate_control](../db/public.market_data_provider_rate_control.md) | `provider` | 外部 API や銘柄マスタを次に取得できる時刻 |

## 保存した値を画面用に組み合わせる

図の矢印は残高ビューが読み取る表を示す。どちらも `LEFT JOIN` を使い、共有データに一致する行がなくても本人の保有行を返す。

```mermaid
flowchart LR
    A["asset_balances"] -->|保有行| AV["asset_balances_view"]
    S["security_prices"] -->|銘柄コード| AV
    F["fund_balances"] -->|保有行| FV["fund_balances_view"]
    C["fund_codes"] -->|正規化したファンド名| FV
    P["fund_prices"] -->|投信協会コード| FV
```

[国内株式のビュー定義](../db/public.asset_balances_view.md)と[投資信託のビュー定義](../db/public.fund_balances_view.md)で結合条件と出力列を確認できる。
共有値と CSV のどちらを使うかは [DB 設計の残高ビューの章](../db-design.md#残高ビュー) を参照。

## 未確認

[ランナー](../../backend/src/db/migrate.rs)に登録されたマイグレーションを基にしている。本番 DB の適用状況、行数、データ内容、提供サービス側の権限設定は確認していない。
