# フォント(Noto Sans JP の自前配信)

`index.html` の `copy-dir` で配信する。外部の Google Fonts には接続しない。
`frontend/style/fonts.css` は同じ Noto Sans JP (可変 wght 400–700、`font-display: swap`)を
追加分、基本分の順に宣言する。後の基本分にだけ `unicode-range` を指定し、
そこにない字が必要なときに追加分を読む。読み込み中や未収録の文字には
`--font-sans` の Yu Gothic・Hiragino・Meiryo などを使う。

| frontend/fonts のファイル | 配分 | バイト数 |
| --- | ---: | ---: |
| NotoSansJP-400-700-basic.woff2 | 992 字 | 250,868 |
| NotoSansJP-400-700-extra.woff2 | 3,215 字 | 759,980 |

元の 4,207 字を維持する。両方を読むと計 1,010,848 バイトで、分割前より 30,248 バイト増える。
`pyftsubset` は左右反転の対になる ‹ と › (U+2039・U+203A)を両方に含めるため、
実際の cmap はそれぞれ 993 字、3,216 字になる。SIL OFL 1.1 の `OFL.txt` は同梱する。

## 分割と確認

リポジトリのルートで次の Python を実行する。使用した版は fonttools 4.68.0、brotli 1.2.1。
分割前の WOFF2 を Git 履歴から読むので、浅い clone では先に該当コミットを取得する。
基本分の候補は ASCII、U+3000〜30FF と、テスト用ファイルを除いた Rust ソースの
`#[cfg(test)]` に続く `mod tests` 宣言より前の文字(コメントを含む)。
宣言後の文字も元の cmap にあれば追加分で表示できる。

```python
from pathlib import Path
from subprocess import check_output, run
from tempfile import TemporaryDirectory
from fontTools.ttLib import TTFont

original = "frontend/fonts/NotoSansJP-400-700.woff2"
rev = "bd60802588b9b52245b6c9d23a4bb014b000ff57"
used = set(range(128)) | set(range(0x3000, 0x3100))
for path in Path("frontend/src").rglob("*.rs"):
    if {"tests.rs", "tests", "testing.rs", "testing"}.intersection(path.parts):
        continue
    source = path.read_text(encoding="utf-8").partition("#[cfg(test)]\nmod tests")[0]
    used.update(map(ord, source))

with TemporaryDirectory() as tmp:
    src = Path(tmp) / "original.woff2"
    src.write_bytes(check_output(["git", "show", f"{rev}:{original}"]))
    full = set(TTFont(src).getBestCmap())
    basic = full & used
    combined = set()
    for name, chars in [("basic", basic), ("extra", full - basic)]:
        out = Path(f"frontend/fonts/NotoSansJP-400-700-{name}.woff2")
        run(["pyftsubset", str(src), "--flavor=woff2", "--layout-features=*",
             "--unicodes=" + ",".join(f"{c:X}" for c in sorted(chars)),
             f"--output-file={out}"], check=True)
        font = TTFont(out)
        cmap = set(font.getBestCmap())
        assert chars <= cmap
        combined.update(cmap)
        assert [(a.axisTag, a.minValue, a.maxValue) for a in font["fvar"].axes] == [("wght", 400, 700)]
        print(name, len(chars), len(cmap), out.stat().st_size)
    assert combined == full

ranges = []
for c in sorted(basic):
    if ranges and ranges[-1][1] + 1 == c:
        ranges[-1][1] = c
    else:
        ranges.append([c, c])
items = [f"U+{a:04X}" if a == b else f"U+{a:04X}-{b:04X}" for a, b in ranges]
print(",\n    ".join(", ".join(items[i:i+10]) for i in range(0, len(items), 10)))
```

出力の先頭 2 行はファイルごとの配分数・cmap の文字数・バイト数。
続く文字範囲を基本分の `unicode-range` に反映し、`npm --prefix frontend run check:css` を実行する。
Chromium のネットワーク欄で、空キャッシュの未ログインホームは基本分のみ、
「髙﨑齋藤あおぞらABC」を含む架空の保有一覧は追加分も取得することを確認する。
読み込み後の字形、金額列の数字、スマホ幅の折り返しを分割前と比較し、再訪時の再転送量も見る。
速度を比べるときはリリース版の CSS・JS・Wasm を Brotli 圧縮して配信し、下り 10 Mbps、
遅延 60 ms で初回を各 5 回計測する。日本語フォントと CSS の `encodedBodySize` の合計、
フォントの `responseEnd`、ホームの紹介文が描画された時刻の中央値を別々に比べる。

## 分割前のフォントの由来

元: https://github.com/google/fonts/raw/main/ofl/notosansjp/NotoSansJP%5Bwght%5D.ttf
道具: `fonttools` の `varLib.instancer` と `pyftsubset`

1. 軸を 400-700 に絞る(本文 400・見出し等 700 の2段だけ使うため)
   `fonttools varLib.instancer NotoSansJP[wght].ttf wght=400:700 -o NotoSansJP-400-700.ttf`
2. 文字を絞って woff2 化(cmap は 4,207 字。常用漢字+旧字体・人名用漢字・
   アプリとモックの使用文字・姓名の表外変体(濵邉鰺峯嶋嵜舘壷𠮷)・
   かな・記号・CJK互換(﨑など)・㈱㈲㈳㍿・半角カナ。囲み数字・囲み英数は対象外)
   `pyftsubset NotoSansJP-400-700.ttf --flavor=woff2
   --text-file=chars.txt --layout-features='kern,palt,vert,halt,ccmp,locl,mark,vhal,vkrn,vpal'`

常用・人名用の典拠は Unihan の `kJoyoKanji`/`kJinmeiyoKanji` と
`常用漢字一覧`・`人名用漢字一覧`(旧字体を含む)。

## 数字と記号の Inter subset(#2042)

金額・率の数字と記号(16 字: `0-9` `,` `.` `¥` `%` `+` `−`(U+2212))だけ Inter を当てる。
日本語・単位(円・株・口・万・千)・括弧など範囲外の文字は後ろの Noto に落ちる。
決めた値(等幅・¥・% の比・字間・マイナスの字形)は `docs/design/numerals.md`。

### ファイル

- `frontend/fonts/numerals/inter-400-700.woff2` (4,128 バイト、可変 wght 400–700、opsz 14 固定、cmap は 16 字ちょうど)
- `frontend/fonts/numerals/OFL-inter.txt` (SIL OFL 1.1 の文面。subset は Modified Version のため同梱)
- `frontend/fonts/numerals/sources.json` (出典: google/fonts のコミット SHA で固定した元ファイルの URL・sha256・軸)

### 当て方

`style/fonts.css` の `@font-face` に `unicode-range`(16 字)を付け、
`Amount` の出す要素(`.numerals`)と数値列(`.col-num`)で
`font-family: var(--font-numerals)`(`'Shoken Numerals'` の後に `--font-sans`)を指定する。
等幅は `tabular-nums`(表は `tabular-nums lining-nums`)と subset の `tnum` で出す。
内部名は Reserved Font Name を避けて `Shoken Numerals` に替えている。

### subset の作り方

`python3 frontend/scripts/build-numerals-fonts.py`(fonttools・brotli が必要)。
`--verify-only` で検証だけを行う。検証の内容は cmap が 16 字ちょうど・
GSUB に `tnum` がある・`tnum` 適用後の 0–9 の送り幅が 1 つにそろうこと(400 と 700)。
