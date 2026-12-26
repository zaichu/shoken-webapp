# CSV取り込みの安全装置

| 用語 | 意味 |
| --- | --- |
| アクティビティ図 | アクティビティ図は、処理の順序と条件による分岐を表す図。 |
| CSV・API | CSVは表形式のテキスト、APIはバックエンドとの通信窓口。 |
| HTML | HTMLはWebページを記述する形式で、ログイン画面やエラーページをCSVと取り違えないために検査する。 |
| 検証・取り込み | 検証（preview）は保存前に有効行とエラーを調べる処理、取り込み（import）は保存を依頼する処理。 |
| 全件置換 | 全件置換は、その種類の保存済み残高を新しいCSVの内容で入れ替える保存方式。 |

ここではGitHubで表示できる `flowchart` を使う。

## 入り口と本文の検査

この図で分かること: 拡張機能からの取得結果と手動ファイルが、同じ本文の検査へ入る流れ。
空・HTML・文字化けは見送り、必要な列がない場合は失敗表示にする。

```mermaid
flowchart TD
    Extension["拡張機能から受信したCSV"] --> File["本文からFileを作る"]
    Manual["手動で選んだFile"] --> Decode["バイトを読む・UTF-8 / Shift-JISの判定"]
    File --> Inspect["guard.inspect: 本文の検査"]
    File -->|"File生成失敗"| Failed["Failed: 失敗表示"]
    Decode --> Inspect
    Inspect --> Broken{"置換文字を含む または HTML?"}
    Broken -->|"はい"| Skip["Skipped: 取り込まない"]
    Broken -->|"いいえ"| Empty{"レコードが空?"}
    Empty -->|"はい"| Skip
    Empty -->|"いいえ"| Columns{"見出し・種類別の必須列あり?"}
    Columns -->|"いいえ"| Failed
    Columns -->|"はい"| Data{"見出し後に空でないデータあり?"}
    Data -->|"いいえ"| Skip
    Data -->|"はい"| Preview["API検証へ（次の図）"]
```

根拠:

- [import.rs](../../frontend/src/features/csv_sync/import.rs) の `import_csv` は受信本文をファイルに変換し、`import_single_file` は手動選択したファイルを `read_file_text` で読む。どちらも `import_with_file` で検査する。
- [guard.rs](../../frontend/src/features/csv_sync/guard.rs) の `inspect` で必須列がなければ `Failed`、その他の検査理由なら `Skipped` になる。
- [csv_flow.rs](../../frontend/src/support/csv_flow.rs) の `record_ranges`・`decode_csv_bytes` が引用符内の改行と文字コードを扱う。

見出しに目印がある種類では先頭10レコード以内を探し、目印なしの取引履歴では先頭レコードを使う。
必須列は列名の前方一致で判定する。これは種類を見分けるための事前検査で、API側の全行の検証に代わるものではない。
手動ファイルの読み込みに失敗した場合、`import_single_file` は空文字列を検査に渡す。

## API検証から確認・取り込みまで

世代は利用者の切り替わりを、実行番号はCSV同期のリセットや次回実行を区別する値。
確認の再開時も本文の検査とAPI検証を行い、保存済み件数との比較だけを省く。

この図で分かること: 検証結果だけで保存に進める場合と、残高の全件置換を止める条件。
件数が半分未満になるときは回答を待ち、確認できない場合は取り込まない。

```mermaid
flowchart TD
    Preview["検証APIへ送信"] --> Valid{"有効行が1件以上?"}
    Preview -->|"通信・API失敗"| Failed["Failed: 失敗表示"]
    Valid -->|"いいえ"| Skip["Skipped: 見送り"]
    Valid -->|"はい"| Replace{"残高の全件置換?"}
    Replace -->|"いいえ: 明細"| Upload["継続条件を確認して取り込みAPIへ"]
    Replace -->|"はい"| Errors{"検証の行エラーあり?"}
    Errors -->|"はい"| Skip
    Errors -->|"いいえ"| Confirmed{"激減確認の はい で再開した?"}
    Confirmed -->|"はい"| Upload
    Confirmed -->|"いいえ"| Count["GET /api/v1/csv-kinds/stats で対象の種類のcountを取得"]
    Count -->|"取得失敗・対象なし・件数不正"| Skip
    Count --> Plunge{"有効行数 × 2 が保存済み件数より小さい?"}
    Plunge -->|"いいえ"| Upload
    Plunge -->|"はい"| Hold["Confirming: 本文と残りを保持して待つ"]
    Hold --> Answer{"利用者の回答"}
    Answer -->|"いいえ"| Skip
    Answer -->|"はい"| Recheck["同じ種類の本文検査からやり直す"]
    Recheck --> Preview
    Upload -->|"応答成功"| Imported["Imported: 応答の件数・行エラーを保持"]
    Upload -->|"現在の実行で失敗"| Failed
```

根拠:

- [csv_sync.rs](../../frontend/src/features/csv_sync.rs) の `CSV_KIND_TABLE` が置換・追記を定め、`alive`・`answer_confirm` が実行の有効性と回答を扱う。
- [import.rs](../../frontend/src/features/csv_sync/import.rs) の `import_with_file` は未確認の全件置換時に `saved_total` を呼ぶ。[api.rs](../../frontend/src/api.rs) の `fetch_csv_kind_stats` で得た統計から `kind_stat` で対象を選ぶ。
- [guard.rs](../../frontend/src/features/csv_sync/guard.rs) の `is_plunge` は `new_rows * 2 < saved_rows` で判定する。半分と等しければ確認しない。

すべての分岐に共通する扱い:

- 自動取り込みの各種類の開始時、取り込み結果の反映時、確認表示・回答時に実行番号とセッション世代を照合する。無効ならその処理を終える。
- 検証後と件数確認後にも照合し、`upload_csv_while_with_progress` の継続条件で後続の送信を止める。送信済みのHTTPリクエストを取り消す保証はない。
- スキップ・失敗した種類のあとも、受信済みの残りがあれば処理する。確認待ちだけは全体を止め、回答後に続ける。
- 保存後は `csv_sync.rs` の `invalidate_list` で生成済みのストアに更新を知らせる。未訪問のページ状態をこのためだけに作らない。

## 種類ごとの送信方式

分割送信は、大きいCSVを複数のリクエストに分ける処理。全件置換の取り込みを分割すると、後の送信が前の結果を消すため分割しない。

| CSVの種類 | 保存方式 | 検証の分割 | 取り込みの分割 |
| --- | --- | --- | --- |
| 国内株式の保有残高 | 全件置換 | しない（口座区切りの文脈を保つ） | しない |
| 投資信託の保有残高 | 全件置換 | する | しない |
| 配当・国内株式の取引・投資信託の取引 | 追記 | する | する |

送信方式は [asset_balance/csv.rs](../../frontend/src/features/asset_balance/csv.rs) の `CSV_CHUNKING`、[fund.rs](../../frontend/src/features/asset_balance/fund.rs) の `FUND_CSV_CHUNKING`、[receipts/csv.rs](../../frontend/src/features/receipts/csv.rs) の `chunking_for` で定める。

分割の基準は500データ行。ただし同じバイト列のレコード群が分割境界をまたがないよう後方へ伸ばすため、500行は厳密な上限ではない。
[csv_flow.rs](../../frontend/src/support/csv_flow.rs) の `preview_csv`・`upload_csv_while_with_progress` は件数と行エラーの位置を補正して結果を結合する。
複数リクエストをまたいだ一括取り消しは実装されていない。後続が失敗した場合、先に成功した取り込みまで未実行として扱えるわけではない。

## 未確認

- 本番CSVや実際の拡張機能で検査を実行していない。入力例・実データ・識別子は記載していない。
- バックエンド内部の置換・重複判定・トランザクションの詳細はこの担当範囲の図には含めていない。
