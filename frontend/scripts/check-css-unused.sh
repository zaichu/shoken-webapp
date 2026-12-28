#!/usr/bin/env bash
# CSS で定義した独自クラスが Rust 側で使われているかを確かめる。
# class="..."・class:name= 指令・文字列リテラル・format! の静的部分を拾い、
# data-testid/testid のみの一致は未使用と数える。
# 使い方: frontend/ で `bash scripts/check-css-unused.sh`
set -euo pipefail
shopt -s extglob globstar nullglob

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
SCRIPT_PATH="$SCRIPT_DIR/$(basename "$0")"
cd "$SCRIPT_DIR/.."

CSS_FILES=(style/!(input|output).css style/components/*.css)
RS_FILES=(src/**/*.rs)

# 引数があるときは自己テスト用の指定として扱う(第1引数=CSS、第2引数以降=Rust)
if [ "$#" -gt 0 ]; then
  CSS_FILES=("$1")
  shift
  RS_FILES=("$@")
fi

# テストで CSS 対応を保証している動的クラス。
# 文字列合成のため静的検索では拾えないが、Rust テストが対応を保証する
TEST_BACKED='^(receipt-tier-|receipt-span-|comp-slice-|comp-bar-fill|comp-legend-dot)'

# CSS のブロックコメント(/* ... */、複数行も)を取り除く。
# コメント内の .rs などの文字列をクラス定義と誤認しないため
strip_css_comments() {
  perl -0777 -pe 's{/\*.*?\*/}{}gs'
}

# url(...) の中身を取り除く(フォント等のパスをクラス定義と誤認しないため)
strip_urls() {
  sed -E -e 's/url\([^)]*\)/url()/g'
}

check_unused() {
  local defined
  defined=$(cat "${CSS_FILES[@]}" | strip_css_comments | strip_urls | grep -oE '\.[a-z][a-z0-9_-]*' | sed 's/^\.//' | sort -u)
  perl -e '
    use strict;
    my $test_backed = shift;
    chomp(my @defined = <STDIN>);
    my %used;

    for my $file (@ARGV) {
      open my $fh, "<", $file or do {
        print STDERR "$file: $!\n";
        exit 1;
      };
      my $in_string = 0;
      while (<$fh>) {
        my @c = split //, $_;
        my $out = "";
        for (my $i = 0; $i < @c; $i++) {
          if ($in_string) {
            $out .= $c[$i];
            if ($c[$i] eq "\\") { $i++; $out .= $c[$i] if $i < @c; }
            elsif ($c[$i] eq "\"") { $in_string = 0; }
          } else {
            if ($c[$i] eq "\"") { $in_string = 1; $out .= $c[$i]; }
            elsif ($c[$i] eq "/" && $i + 1 < @c && $c[$i + 1] eq "/") { last; }
            elsif ($c[$i] eq "/" && $i + 1 < @c && $c[$i + 1] eq "*") {
              $i += 2;
              while ($i < @c && !($c[$i] eq "*" && $i + 1 < @c && $c[$i + 1] eq "/")) { $i++; }
              $i++;
            } else { $out .= $c[$i]; }
          }
        }
        $out =~ s/(data-)?testid="[^"]*"//g;
        $out =~ s/(data-)?testid=\x27[^\x27]*\x27//g;
        $out =~ s/(data-)?testid=\{[^}]*\}//g;
        $used{$_} = 1 for $out =~ /[A-Za-z0-9_-]+/g;
      }
    }

    my @unused = grep { !/$test_backed/ && !$used{$_} } @defined;
    print STDERR "ERROR: 未使用のCSSクラス: .$_\n" for @unused;
    exit 1 if @unused;
    print "  OK: 未使用クラスなし\n";
  ' -- "$TEST_BACKED" "$@" <<<"$defined"
}

if [ "$#" -eq 0 ]; then
  check_unused "${RS_FILES[@]}"
  status=$?
  [ "$status" -ne 0 ] && exit "$status"

  # 自己テスト: testid のみの一致は未使用、class=/class:/format! の静的部分は使用中、
  # テスト保証の動的クラスは対象外。CSS/Rust のコメントは無視する
  tmp_invalid=$(mktemp -d)
  printf '/* See component.rs for .commented-gone */\n.used-basic{color:red}.unused-gone{color:red}.testid-only{color:red}.used-directive{color:red}.used-format{color:red}.gone-widget{color:red}.receipt-tier-fixture{color:red}\n' >"$tmp_invalid/check.css"
  printf '.used-escaped{}.used-raw{}.used-after{}.block-only{}.attr-only{}.single-only{}.partial{}.next-comment{}\n' >>"$tmp_invalid/check.css"
  cat >"$tmp_invalid/check.rs" <<'EOF'
let escaped = "\" // used-escaped /* text */";
let raw = r##"start
// used-raw "quoted" /* text */"##;
view! {
  // gone-widget was deleted
  {/* block-only */}
  <span data-testid='single-only' />
  <span testid={"attr-only"} class="used-after partial-long pre_partial Xpartial" />
  <div class="used-basic">
    <span data-testid="testid-only">x</span>
    <div class:used-directive=flag />
    <p class=format!("used-format {extra}")>y</p>
    <p class=format!("receipt-tier-{}", level)>z</p>
  </div>
}
EOF
  printf 'let raw = r#"single " inside"#;' >>"$tmp_invalid/check.rs"
  printf '// next-comment\n' >"$tmp_invalid/next.rs"
  invalid_output=""
  invalid_status=0
  if invalid_output=$(bash "$SCRIPT_PATH" "$tmp_invalid/check.css" "$tmp_invalid/check.rs" "$tmp_invalid/next.rs" 2>&1); then
    invalid_status=0
  else
    invalid_status=$?
  fi
  rm -rf "$tmp_invalid"
  if [ "$invalid_status" -ne 1 ]; then
    echo "ERROR: 未使用クラス検査の自己テストが exit 1 になりません" >&2
    exit 1
  fi
  expected=$(printf '.%s\n' \
    attr-only block-only gone-widget next-comment partial single-only testid-only unused-gone)
  if [ "$(awk '{print $NF}' <<<"$invalid_output")" != "$expected" ]; then
    echo "ERROR: 未使用クラス検査の自己テストの検出結果が一致しません" >&2
    printf '%s\n' "$invalid_output" >&2
    exit 1
  fi
  echo "  OK: 違反fixtureの自己テスト"

  tmp_valid=$(mktemp -d)
  printf '/* See component.rs for details */\n.ok-one{color:red}\n' >"$tmp_valid/check.css"
  printf 'let url = "https://example.com/x";\n<div class="ok-one">x</div>\n' >"$tmp_valid/check.rs"
  valid_output=""
  if ! valid_output=$(bash "$SCRIPT_PATH" "$tmp_valid/check.css" "$tmp_valid/check.rs" 2>&1); then
    echo "ERROR: 未使用クラス検査が使用中クラスを誤検知しました" >&2
    printf '%s\n' "$valid_output" >&2
    rm -rf "$tmp_valid"
    exit 1
  fi
  rm -rf "$tmp_valid"
  echo "  OK: 正常fixtureの自己テスト"
  echo "OK: 未使用クラスはありません"
  exit 0
fi

check_unused "${RS_FILES[@]}"
