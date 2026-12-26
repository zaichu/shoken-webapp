# Cookie ポリシー

最終更新日: 2026年12月26日

## 1. Cookie の利用概要

本サービスは、ログイン状態の維持、端末の識別、ログインやアカウント削除の安全確認に Cookie を使います。

## 2. 使用する Cookie

本サービスの Cookie は暗号化された通信でのみ送信され、ページ内のスクリプトからは読み取れません。

| 名前 | 目的 | 有効期間 |
|---|---|---|
| `__Host-session_token` | ログイン状態を保つ | ログインから7日間。ログアウトまたはアカウント削除で無効 |
| `device_id` | 端末を識別し、新しい端末からのログインや、同じ端末での国・地域の変化を検知する | 最後のログインから365日間 |
| `oauth_state`、`oauth_pkce_verifier`、`oauth_nonce` | Google でのログインを開始した本人の手続きであることを確認する | 最長10分間。ログイン成功時に削除 |
| `account_delete_confirmation` | アカウント削除の直前に確認操作があったことを確かめる | 最長10分間 |

端末識別用の Cookie はログアウトやアカウント削除の後もブラウザに残ります。ブラウザの設定から削除できます。

本サービス自体はトラッキング目的のサードパーティ Cookie を使用しません。

ただし、利用している外部サービス（Cloudflare 等）がインフラ運用上の Cookie を設定する場合があります。

## 3. ブラウザ内ストレージの利用

ログイン状態の管理(タブ間の同期・ログアウト処理の継続)と、端末ごとの表示・動作設定の保存のために `localStorage` を使用します。保存するのは以下のフラグ・タイムスタンプ・設定値のみで、証券データや個人情報は保存しません。`sessionStorage` は使用しません。

| キー | 値 | 目的 |
|---|---|---|
| `last_activity_at` | 最終操作の時刻（ミリ秒） | 複数タブ間で最終操作時刻を共有し、無操作時の自動ログアウト判定に使うため |
| `pending_logout` | フラグ | ログアウト処理の再試行中を示し、ページ再読み込み後も再試行を継続するため |
| `logout_at` | ログアウト通知の時刻（ミリ秒） | BroadcastChannel が使えない環境で他タブへログアウトを通知するため |
| `logout_claimed_at` | 自動ログアウトを始めた時刻（ミリ秒） | 複数タブで同時に無操作の期限が切れたとき、ログアウト処理を1回だけにするため |
| `setting_asset_sort` | 並び項目と方向（例: `market_value:desc`） | 資産管理を開いたときの初期の並び順 |
| `setting_receipts_initial_tab` | タブ種別（`dividend` / `stock` / `fund`） | 取引明細を開いたときの初期タブ |
| `setting_amount_unit` | 表示単位（`yen` / `sen` / `man`） | 金額を円・千円・万円のどれで表示するか |
| `setting_auto_logout_minutes` | 分数（`15` / `30` / `60`） | 無操作時の自動ログアウトまでの時間 |
| `setting_theme` | テーマ（`system` / `light` / `dark`） | 画面のテーマ（ライト/ダーク/OS の設定に合わせる） |

設定値は端末ごとに保存され、端末間では同期されません。値が不正な場合や読み取れない場合は既定値が使われます。

また、タブ間通信に BroadcastChannel（`shoken_session`）、排他制御に Web Locks（`logout_claim`）を使用しますが、これらは永続化されません。

## 4. Cookie の管理

ブラウザの設定から Cookie を無効化することができます。ただし、認証 Cookie を無効化するとログイン機能が利用できなくなります。

- [Chrome の Cookie 設定](https://support.google.com/chrome/answer/95647)
- [Firefox の Cookie 設定](https://support.mozilla.org/ja/kb/enable-and-disable-cookies-website-preferences)
- [Safari の Cookie 設定](https://support.apple.com/ja-jp/guide/safari/sfri11471/mac)

## 5. お問い合わせ

Cookie の利用に関するご質問は GitHub の [Issues](https://github.com/zaichu/shoken-webapp/issues) までお寄せください。
