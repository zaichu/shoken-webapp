# フロントエンドの構造と画面遷移

| 用語 | 意味 |
| --- | --- |
| Leptos・CSR | Leptos は Rust で画面と状態の連動を書くライブラリで、このアプリではブラウザ内で画面を作る CSR（クライアント側描画）を使う。 |
| Wasm | Wasm はブラウザで Rust のビルド結果を実行する形式。 |

起動・状態・通信の順序は [処理のシーケンス](12-frontend-sequences.md) を参照。

配信・移行の説明は既存の [Cloudflare Pages 移行記録](cloudflare-pages.md)・[Cloudflare Workers 移行記録](cloudflare-workers-backend.md) に任せ、ここではフロントエンド内部を扱う。
現行のシステム全体は [architecture.md](../architecture.md)、境界の方針は [ADR 0001](../adr/0001-keep-axum-and-harden-api.md) を参照する。

## コンポーネントと依存

| 用語 | 意味 |
| --- | --- |
| コンポーネント | コンポーネントは、画面や機能を組み立てる部品。 |
| ストア・モデル | ストア（store）は画面の状態と非同期処理を持つ場所。モデル（model）は表示用の値の計算などを行う場所。 |
| API・DTO | API はバックエンドとの通信窓口、DTO は通信で受け渡すデータの型。 |

以下の矢印は、呼び出しまたは型・関数の参照を表す。

この図で分かること: `app` が画面・共通状態を組み立て、機能が共通部品と通信処理を使う。
`model` は最上位のディレクトリではなく、各機能の中にある。取引明細を例に内部も示す。

```mermaid
flowchart TB
    Main["main.rs: 起動"] --> App["app.rs: 画面の選択・状態の提供"]
    App --> Session["session: ログイン状態"]
    App --> Settings["settings: 利用者の設定"]
    App --> Pages["features: 各画面の入口"]
    Pages --> Ui["ui: 共通の画面部品"]
    Pages --> View["receipts/view: 取引明細の画面"]
    View --> Store["receipts/store: 一覧・タブの状態"]
    View --> Filter["receipts/filter: 検索"]
    Store --> Kind["receipts/kind: 種類別の取得・変換"]
    Kind --> Model["receipts/model: 日付キーなど"]
    Filter --> Support["support: 検索・ページ結合・CSV"]
    Kind --> Support
    Session --> Client["api/client: 通信とエラー"]
    Support --> Client
    Kind --> Dto["api/dto: 通信の型"]
    Dto --> Shared["shared: 共通の型・計算"]
    Model --> Shared
```

根拠:

- [`frontend/src/main.rs:13`](../../frontend/src/main.rs#L13): `App` をブラウザの本文へ取り付ける。
- [`frontend/src/app.rs:247`](../../frontend/src/app.rs#L247): 設定・セッション・CSV同期状態の提供と画面の選択。
- [`frontend/src/features/receipts/view.rs:24`](../../frontend/src/features/receipts/view.rs#L24): ストア取得と共通のページ枠。
- [`frontend/src/features/receipts/view/main_content.rs:1`](../../frontend/src/features/receipts/view/main_content.rs#L1): 検索・共通部品の利用。
- [`frontend/src/features/receipts/store.rs:298`](../../frontend/src/features/receipts/store.rs#L298): `tab.fetch_list()` を非同期で実行する。
- [`frontend/src/features/receipts/kind.rs:16`](../../frontend/src/features/receipts/kind.rs#L16): model・support・DTOの参照。取得本体は同ファイルの `load_tab`（930行）。
- [`frontend/src/features/receipts/filter.rs:1`](../../frontend/src/features/receipts/filter.rs#L1): 共通の検索処理への依存。
- [`frontend/src/features/receipts/model.rs:1`](../../frontend/src/features/receipts/model.rs#L1): shared の型・関数と日付キー計算。
- [`frontend/src/support/pagination.rs:49`](../../frontend/src/support/pagination.rs#L49)・[`frontend/src/session.rs:110`](../../frontend/src/session.rs#L110): `ApiClient` の利用。
- [`frontend/src/api/dto.rs:3`](../../frontend/src/api/dto.rs#L3): shared の通信型を再公開する。

図は代表的な依存に絞っている。`features` にはホーム・資産管理・銘柄検索・CSV管理・設定・ログインなどもあり、すべてが同じ内部構造を持つわけではない。

## URL と画面

ルートは、URLのパスと表示する画面の対応。SPA はページ全体を読み込み直さず画面を切り替える方式。

この図で分かること: パスに応じて `App` がどの画面を作るか。これはルートの対応図で、画面間のリンクは次の図に示す。
認証が必要なパスは、セッション確認後に未ログインなら `/login` へ移る。

```mermaid
flowchart LR
    Url["現在のURL"] --> Gate{"セッション確認と保護パス判定"}
    Gate -->|"保護パス・未ログイン"| Login["/login: LoginPage"]
    Gate -->|"表示可能"| Route["route_for_path"]
    Route -->|"/"| Home["HomePage"]
    Route -->|"/search"| Search["StockSearchPage"]
    Route -->|"/receipts"| Receipts["ReceiptsPage"]
    Route -->|"/assetbalance"| Assets["AssetBalancePage"]
    Route -->|"/assetbalance/composition"| Composition["AssetBalanceCompositionPage"]
    Route -->|"/assetbalance/holdings/:id"| Holding["AssetBalanceHoldingPage"]
    Route -->|"/assetbalance/funds/:id"| Fund["AssetFundHoldingPage"]
    Route -->|"/csv と旧CSVパス"| Csv["CsvPage"]
    Route -->|"/settings"| Settings["SettingsPage"]
    Route -->|"/login"| Login
    Route -->|"/404・不明パス"| Missing["NotFoundPage"]
    Login -->|"ログイン済みなら / に置換"| Home
```

根拠:

- [`frontend/src/app.rs:69`](../../frontend/src/app.rs#L69): 詳細IDの判定、ルート対応、保護パス判定。
- [`frontend/src/app.rs:342`](../../frontend/src/app.rs#L342): 不明パスを `/404`、未認証の保護パスを `/login`、認証済みのログイン画面を `/` へ置換する。
- [`frontend/src/app.rs:391`](../../frontend/src/app.rs#L391): セッション確認中は読み込み表示、その後に画面を作る。

`/receipts`・`/assetbalance`・`/settings`・`/csv` と、`/receipts/`・`/assetbalance/`・`/settings/` 配下は保護対象。
図の `:id` は説明用の表記で、コードでは空でなく `/` を含まない末尾をIDとして渡す。
クエリ文字列は画面の再描画を起こすが、ルートの判定はパス部分で行う。

| 旧パス | 現在表示する画面 |
| --- | --- |
| `/receipts/conditions` | 取引明細 |
| `/receipts/csv`・`/receipts/csv/delete` | CSV管理 |
| `/assetbalance/csv`・`/assetbalance/csv/delete` | CSV管理 |

旧パスは同じ画面に対応付ける実装で、必ず `/csv` にURLを書き換える実装ではない。

## 主な画面間の導線

この図で分かること: 共通ナビゲーションと、資産管理・取引明細から実際に出ている主なリンク。
認証の判定は上の図の共通処理を通る。

```mermaid
flowchart TB
    Nav["共通ナビゲーション"] --> Home["ホーム /"]
    Nav --> Assets["資産管理 /assetbalance"]
    Nav --> Receipts["取引明細 /receipts"]
    Nav --> Search["銘柄検索 /search"]
    Menu["アカウントメニュー"] --> Settings["設定 /settings"]
    Menu -->|"データをエクスポート"| Data["設定のデータ欄 /settings#data"]
    Home --> Csv["CSV管理 /csv"]
    Menu --> Csv
    Receipts --> Csv
    Assets --> Csv
    Csv -->|"戻る"| Previous["遷移元（不明なら原則資産管理）"]
    Assets --> Composition["構成比 /assetbalance/composition"]
    Assets -->|"国内株式の銘柄コードを指定"| Search
    Assets --> Fund["保有ファンド詳細 /assetbalance/funds/:id"]
    Composition --> Previous
    Fund --> Previous
```

根拠:

- [site.rs](../../frontend/src/ui/site.rs) の `BottomNav` と [user_menu.rs](../../frontend/src/ui/site/user_menu.rs) の `UserMenu` が共通ナビゲーションと設定・CSV管理・エクスポートへのリンクを表示する。
- [composition_card.rs](../../frontend/src/features/home/view/composition_card.rs) の `CompositionCard` と [取引明細](../../frontend/src/features/receipts/view.rs) の `ReceiptsPage` からCSV管理に移動する。
- [search_bar.rs](../../frontend/src/features/asset_balance/view/search_bar.rs) の `AssetMobileSearchEntry` は構成比・CSV管理に、[all_list.rs](../../frontend/src/features/asset_balance/view/all_list.rs) の `AssetMergedRow` は銘柄検索・保有ファンド詳細にリンクする。
- 国内株式のリンクは [holdings.rs](../../frontend/src/features/asset_balance/holdings.rs) の `holding_stock_href` が作る。旧詳細URLも [holding_detail_page.rs](../../frontend/src/features/asset_balance/view/holding_detail_page.rs) の `AssetBalanceHoldingPage` が保有行を特定できれば銘柄検索に移す。
- [page_frame.rs](../../frontend/src/ui/page_frame.rs) の `BackLink` は遷移元を優先し、不明なら `default_back` で戻り先を決める。

通常の同一サイト内のルート相対リンクは `App` が受け取り、履歴・表示・スクロール・フォーカスを更新する。
修飾キー付きクリック、ダウンロード、新しいタブ向けリンクなどはブラウザに任せる。
[app.rs](../../frontend/src/app.rs) の `intercept_link_clicks` が通常クリックを処理し、`follow_browser_history` が戻る・進むの `popstate` で現在パスを更新する。

## 未確認

- 本番ブラウザでの遷移・表示結果は確認していない。図はコード上の分岐とリンクを表す。
