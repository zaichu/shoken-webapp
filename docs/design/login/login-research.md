# ログイン画面の調査と見本寸法

調査日: 2026-12-17

## 実在サービスのログイン画面

各社の公開ログイン画面を確認し、画面構成・サービス名の示し方・認証方法の案内を比較した。各社で認証方式や対象商品の数が異なるため、見た目の寸法をそのまま転用せず、ログイン画面に必要な情報の優先順位を参考にした。

| サービス | 確認できた構成・特徴 | 出典 |
| --- | --- | --- |
| マネーフォワード ME | 「マネーフォワード ME へのログイン」とサービス名を先に示し、共通IDのログインへ進ませる。ID画面は入力とログイン方法を分けている | [ME ログイン](https://moneyforward.com/login)、[Money Forward ID サインイン](https://id.moneyforward.com/sign_in) |
| 楽天証券 | 「総合口座ログイン」を見出しにし、ログインID・パスワードとログイン支援をまとめる。パスキーは別の手段として明示 | [楽天証券 総合口座ログイン](https://www.rakuten-sec.co.jp/ITS/V_ACT_Login.html)、[スマートフォン版](https://www.rakuten-sec.co.jp/smartphone/login.html) |
| SBI証券 | 「ログイン」を見出しにし、パスキーとパスワードの方法を区分して提示。ログイン支援への入口も近接 | [SBI証券 ログイン](https://login.sbisec.co.jp/) |
| WealthNavi | 資産運用サービスのログインとして提供。ID・パスワードやパスキーを使う流れを公式ヘルプで案内 | [WealthNavi ログイン](https://invest.wealthnavi.com/)、[ログイン方法の案内](https://support.wealthnavi.com/hc/ja/articles/115007177047-%E3%82%A6%E3%82%A7%E3%83%AB%E3%82%B9%E3%83%8A%E3%83%93%E3%82%A2%E3%83%97%E3%83%AA%E3%81%AB%E3%81%AF%E3%81%A9%E3%81%AE%E3%82%88%E3%81%86%E3%81%AB%E3%83%AD%E3%82%B0%E3%82%A4%E3%83%B3%E3%81%A7%E3%81%8D%E3%81%BE%E3%81%99%E3%81%8B) |
| 松井証券 | 複数の取引サービスへのログイン入口を用途別に分け、PC・スマートフォンの行き先を区別。セキュリティ上の注意も目立つ位置に置く | [松井証券 お客様サイト ログイン](https://www.matsui.co.jp/login/) |
| あかつき証券 | 「あかつき資産ナビ」と残高照会を別サービスとして示し、ログイン前に閲覧できる情報の範囲もサービス名の下で特定 | [あかつき証券 ログイン](https://www.akatsuki-sc.com/login/) |

### 共通して採用する情報設計

- サービス名または対象口座をログイン操作より前に特定できるようにする。
- 認証方法が複数あるサービスは方法を分けて示す。証券Web は Google のみなので、方式を増やさず主操作を1つにする。
- ログイン画面内で「ログイン」と「ログインしてください」を重ねず、見出しを1つにする。
- 説明がなくてもサービス名と操作が読み取れる構成にし、補足文を足さない。

## 見本に適用する数値

競合画面の寸法を推定で転用せず、既存デザインシステムの値と公式 Google ガイドの指定値から決める。

| 要素 | 見本の値 | 根拠 |
| --- | ---: | --- |
| ヘッダー高 | 56px | 既存 `PageFrame` の PC ヘッダー高 |
| ロゴマーク | 28 × 28px | 既存 `PageFrame` のロゴ |
| ロゴ文字 | 16px、太字 | 既存本文の文字階層 |
| ページ余白 | 左右16px | スマホの既存ルール |
| ログインのまとまり | 最大幅448px、PC内側余白32px | 4px 基準の余白と単一操作のまとまり |
| スマホ内側余白 | 左右20px、上下24px | 4px 基準。幅390pxでも操作を十分に確保 |
| 見出し | PC 24px、スマホ20px、行間1.25 | 既存の見出し段階 |
| 見出しと操作の間 | 24px | 既存の4pxグリッド |
| Google ボタン高 | 48px | タッチ対象の最小44pxを確保し、4pxグリッドに合わせる |
| Google ロゴ | 幅20px、縦横比維持（公式画像比で約20.4px高） | Google 公式の標準カラー「G」を使用 |
| Google ロゴ前の余白 | 12px | Google Web 向けガイド |
| Google ロゴと文字の間 | 10px | Google Web 向けガイド |
| Google ボタン文字の後ろの余白 | 12px | Google Web 向けガイド |
| Google ボタン文字 | 14px / 20px、weight 500 | Google 公式の Light ボタン仕様 |
| Google Light ボタン | 背景 `#FFFFFF`、内側1px境界 `#747775`、文字 `#1F1F1F` | Google 公式の Light ボタン仕様 |
| レイアウト切替 | 1024px未満で1列 | 既存デザインシステムの `lg` 境界 |

Google のガイドはボタンを画面幅に合わせて拡大縮小することを許容し、ロゴの縦横比を維持するよう指定している。Google ロゴは標準カラーのまま白い背景上に置き、ボタン全体を紺で塗らない。紺は証券Webのワードマークと見出しに用い、色面・帯・装飾図は追加しない。

## 参照したデザインシステム

- `docs/design/design-directions.md`: C の骨格を基本とし、スマホでは1列・広い余白を優先。
- `docs/design/design-system.md` および `docs/design/work/phase4-codex/foundations.md`: 文字段階、4px余白、1024px境界、既存のロゴ・色・部品。
- `frontend/src/ui/page_frame.rs`: 既存ログイン後ページの 56px ヘッダーと 28px ロゴ。
- `frontend/style/input.css`: ページ背景 `#f3f5f8`、文字 `#111827`、紺 `#0f2a4a`、境界 `#d1d5db`。

## Google 公式サインインボタン

- [Sign in with Google Branding Guidelines](https://developers.google.com/identity/branding-guidelines)
- Web・Android の余白: ロゴ前12px、ロゴと文字の間10px、文字の後ろ12px。
- Light: 背景 `#FFFFFF`、境界 `#747775`（内側1px）、文字 `#1F1F1F`。
- ロゴは標準カラーの「G」。色を変更せず、白い背景に置き、縦横比を変えない。
- ボタン文言の日本語化は可能。ユーザーが Google アカウントを作成するのではなく、対象サービスへログインする動作だと明確にする。
- Google Identity Services のボタンを使う方法が推奨。独自見本でも公式ボタンの色・ロゴ・余白規則を採用する。
- ロゴ画像 `google-g.png` は [Google 公式ロゴ素材](https://developers.google.com/static/identity/images/g-logo.png) を使用。
