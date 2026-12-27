# DB 設計の意図と関係

各表の役割とビューの結合図は [データモデル](design/02-data-model.md)、列・制約・索引は [自動生成したスキーマ一覧](db/README.md) を参照。
スキーマの正本は [マイグレーション](../backend/migrations/) にある。適用の仕組みは [マイグレーションの README](../backend/migrations/README.md) にまとめている。

## 設計原則

### 取引明細は追記し、残高は置き換える

取引明細は過去の事実を残す。配当の税引後受取額、国内株式の売却額、投資信託の解約単価など、種類ごとに必要な列が異なるため、3表に分けている。
[配当](db/public.dividends.md#indexes)・[国内株式](db/public.domestic_stocks.md#indexes)・[投資信託](db/public.mutualfunds.md#indexes)のいずれも、`user_id`、`content_hash`、`occurrence_index` の組を一意にする。
同じ内容が CSV 内に複数回現れたときは出現順で区別し、同じ CSV を再度取り込んでも明細が増えないようにする。

売買明細だけでは現在の保有を復元できないため、残高は利用者ごとに対象の CSV で置き換える。
[国内株式残高](db/public.asset_balances.md#indexes)には `user_id`、`security_code`、`account` の複合一意索引がある。
[投資信託残高](db/public.fund_balances.md#indexes)では同じファンド・口座の複数行を許す。

### 個人の CSV と市場データを分ける

利用者が取り込んだ価格は本人の残高表に保存する。共有の価格表には定期処理で取得した値を保存し、
[株価と基準価額の更新関数](../backend/migrations/0106_limited_functions.sql)は保存済みの基準日より古い値で上書きしない。
表示時に残高ビューで両者を組み合わせる。これにより、以前起きた[個人の CSV の価格が共有の確定価格を上書きする不具合](https://github.com/zaichu/shoken-webapp/issues/1337)を防ぐ。

## 銘柄マスタとキャッシュを分ける理由

`stock` に採用するのは、J-Quants の5文字コードの末尾が `0` の銘柄で、先頭4文字を使う。
株価や配当の取得対象にはマスタにないコードも含まれるため、キャッシュからマスタへの外部キーを設けていない。
[銘柄検索](../backend/src/services/stock.rs)では `stock.code` と `security_prices.security_code` を `LEFT JOIN` し、株価を未取得の銘柄も返す。
更新の単位も異なる。表を分けると、マスタを全置換しても取得済みの株価や配当が残る。

| 表 | 更新方法 | 取得失敗時 |
| --- | --- | --- |
| [stock](../backend/src/services/stock_master.rs) | J-Quants の上場一覧を初回と週次に全置換 | 採用できる銘柄が0件の場合も前回の一覧を残す |
| [security_prices](../backend/src/services/stock_price.rs) | 5分ごとに最大15銘柄の終値を Yahoo から取得 | 前回値を残す |
| [dividend_per_share_cache](../backend/src/services/dividend_cache.rs) | J-Quants からの取得成功後、7日で再取得対象にする | 状態とエラーを記録し、間隔を空けて再試行する |

株価と配当は銘柄ごとに現在の値を1行で持ち、時系列の履歴は保存しない。上場一覧は全置換するため、上場廃止フラグも持たない。
検討した統合案と採用しなかった理由は [ADR 0002](adr/0002-separate-stock-master-and-caches.md) を参照。

## 残高ビュー

両ビューとも呼び出し元の権限で読み取る。`balance_as_of` は CSV に明記された保有基準日で、価格の基準日とは区別する。

### 国内株式

[asset_balances_view](../backend/migrations/0143_asset_balance_csv_price.sql) は取込日（`created_at` の日本時間の日付）以降の共有終値を優先する。
取込日より古い終値を使うのは、CSV の現在値が 0 以下の場合か、現在値と前日比がともに共有値と一致する場合に限る。
これにより分割当日の株数に分割前の株価を掛けず、休場日や寄り付き前には一致する終値の日付を残せる。

- 共有終値を使うときは前日終値との差を前日比とし、前日終値が不明なら 0 を返す。取込日より後に分割・併合があり、終値が権利落ち日以降で比率の分子・分母が正なら、株数にその比率を、平均取得単価に逆比率を掛ける。
- CSV を使うときは `csv_current_price` と `csv_daily_change` を返し、`price_as_of` と `prev_close` は `NULL` にする。

### 投資信託

[fund_balances_view](../backend/migrations/0142_fund_csv_latest.sql) は、[公表済みと見込む基準日](../backend/migrations/0103_shared_masters_and_caches.sql)（`expected_nav_date`）を基に、次の順で基準価額を選ぶ。

1. 共有値の基準日が公表見込日以降なら共有値を使う。
2. CSV に明記された基準日が公表見込日以降なら CSV を使う。明記がない場合は、公表見込日の日本時間23時以降に取り込んだ CSV を最新とみなす。
3. どちらも最新でなければ、共有値の基準日が残高表の `price_as_of` の3日前以降なら共有値を使い、それ以外は CSV を使う。`price_as_of` には [取込時](../backend/src/services/fund_balance.rs) に CSV の基準日か、記載がなければ推定日を保存する。

`price_source` は採用元（`api` または `csv`）、`nav_is_latest` は採用した値が最新かを示す。
`confirmed_price_as_of` は採用元で確認できた日付だけを返し、CSV に日付がない場合の推定日は含めない。

共有値を採用したときだけ、口数 × 基準価額 ÷ 10,000 の円未満を切り捨てて評価額を求め、評価損益と損益率を再計算する。取得総額が正でなければ損益率は `NULL` になる。
CSV を採用したときは、取り込んだ評価額・評価損益・損益率をそのまま返す。
