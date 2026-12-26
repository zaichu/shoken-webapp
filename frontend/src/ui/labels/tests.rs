use super::*;
use std::path::{Path, PathBuf};

#[test]
fn cumulative_slider_valuetext_reads_month_dividend_and_total() {
    let current = cumulative_slider_valuetext(6, "¥34,200", "¥120,000", None);
    assert!(current.contains("¥34,200") && current.contains("¥120,000"));
    let both = cumulative_slider_valuetext(6, "¥34,200", "¥120,000", Some(("¥20,000", "¥100,000")));
    assert!(both.contains(&current));
    assert!(both.contains("¥20,000") && both.contains("¥100,000"));
}

#[test]
fn previous_cumulative_label_includes_the_period() {
    assert_eq!(cumulative_previous_label(1), "前年(1月まで)");
    assert_eq!(cumulative_previous_label(12), "前年(12月まで)");
}

#[test]
fn receipt_date_labels_keep_their_year_month_and_day_parts() {
    assert_eq!(receipt_year_month_day_label("2024", 3, 1), "2024年3月1日");
    assert_eq!(
        receipt_year_month_day_label("2026", 10, 21),
        "2026年10月21日"
    );
    assert_eq!(receipt_year_month_day_label("2026", 1, 5), "2026年1月5日");
}

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn collect_rs_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).expect("src ディレクトリを読める");
    for entry in entries {
        let path = entry.expect("ディレクトリ項目を読める").path();
        if path.is_dir() {
            collect_rs_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// 検査そのものと用語集(禁止語の一覧を含む)は検査対象から外す
fn is_glossary_file(path: &Path) -> bool {
    let relative = path.trim_prefix(source_root());
    relative == Path::new("ui/labels.rs") || relative.starts_with("ui/labels")
}

fn is_csv_input_file(path: &Path) -> bool {
    let relative = path.trim_prefix(source_root());
    relative == Path::new("csv_input.rs")
}

/// 閉じ引用符の位置。文字リテラルでない(ライフタイム)場合は None
fn char_literal_end(source: &str, index: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    match bytes.get(index + 1) {
        Some(b'\\') => {
            let mut cursor = index + 2;
            while cursor < bytes.len() && bytes[cursor] != b'\'' && bytes[cursor] != b'\n' {
                cursor += 1;
            }
            (bytes.get(cursor) == Some(&b'\'')).then_some(cursor + 1)
        }
        Some(_) => (bytes.get(index + 2) == Some(&b'\'')).then_some(index + 3),
        None => None,
    }
}

fn read_string(source: &str, index: usize) -> (String, usize) {
    let bytes = source.as_bytes();
    let mut value = String::new();
    let mut cursor = index + 1;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => {
                if let Some(character) = source[cursor + 1..].chars().next() {
                    value.push(character);
                    cursor += 1 + character.len_utf8();
                } else {
                    cursor += 1;
                }
            }
            b'"' => return (value, cursor + 1),
            _ => {
                let character = source[cursor..].chars().next().unwrap();
                value.push(character);
                cursor += character.len_utf8();
            }
        }
    }
    (value, cursor)
}

/// ソースから文字列リテラルの中身と開始行を取り出す。
/// コメントを読み飛ばすので、画面に出る文言だけを検査できる
fn string_literals_with_lines(source: &str) -> Vec<(String, usize)> {
    let bytes = source.as_bytes();
    let mut literals = Vec::new();
    let mut index = 0;
    let mut line = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\n' => {
                line += 1;
                index += 1;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index += 2;
                while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/')
                {
                    if bytes[index] == b'\n' {
                        line += 1;
                    }
                    index += 1;
                }
                index = (index + 2).min(bytes.len());
            }
            b'r' => {
                let mut cursor = index + 1;
                while bytes.get(cursor) == Some(&b'#') {
                    cursor += 1;
                }
                if bytes.get(cursor) != Some(&b'"') {
                    index += 1;
                    continue;
                }
                let terminator = format!("\"{}", "#".repeat(cursor - index - 1));
                let rest = &source[cursor + 1..];
                match rest.find(&terminator) {
                    Some(end) => {
                        let value = rest[..end].to_string();
                        let start = line;
                        line += value.matches('\n').count();
                        literals.push((value, start));
                        index = cursor + 1 + end + terminator.len();
                    }
                    None => index = bytes.len(),
                }
            }
            b'"' => {
                let (value, next) = read_string(source, index);
                let start = line;
                line += value.matches('\n').count();
                literals.push((value, start));
                index = next;
            }
            b'\'' => match char_literal_end(source, index) {
                Some(end) => index = end,
                None => index += 1,
            },
            _ => index += 1,
        }
    }
    literals
}

fn string_literals(source: &str) -> Vec<String> {
    string_literals_with_lines(source)
        .into_iter()
        .map(|(value, _)| value)
        .collect()
}

fn contains_japanese(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{3000}'..='\u{303F}' | '\u{3040}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}')
    })
}

fn is_test_code_path(relative: &Path) -> bool {
    let text = relative.to_string_lossy().replace('\\', "/");
    text.ends_with("/tests.rs")
        || text.contains("/tests/")
        || text == "testing.rs"
        || text.starts_with("testing/")
}

fn is_delivery_excluded_line(line: &str) -> bool {
    const MARKERS: &[&str] = &[
        "console::",
        "JsValue::from_str",
        "log!",
        "tracing::",
        "eprintln!",
        "println!",
        "dbg!",
        "expect(",
        "panic!(",
        "unreachable!(",
        "unimplemented!(",
    ];
    MARKERS.iter().any(|marker| line.contains(marker))
}

fn blank_range(source: &mut [u8], start: usize, end: usize) {
    let end = end.min(source.len());
    for byte in &mut source[start..end] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}

fn blank_cfg_test_regions(source: &str) -> String {
    let mut blanked = source.as_bytes().to_vec();
    let mut search_from = 0;
    while let Some(offset) = source[search_from..].find("#[cfg(test)]") {
        let attribute = search_from + offset;
        let mut cursor = attribute + "#[cfg(test)]".len();
        while cursor < source.len() && source.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if source[cursor..].starts_with("mod")
            && source[cursor + 3..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
        {
            let mut rest = cursor + 3;
            while rest < source.len() && source.as_bytes()[rest].is_ascii_whitespace() {
                rest += 1;
            }
            while rest < source.len()
                && (source.as_bytes()[rest].is_ascii_alphanumeric()
                    || source.as_bytes()[rest] == b'_')
            {
                rest += 1;
            }
            while rest < source.len() && source.as_bytes()[rest].is_ascii_whitespace() {
                rest += 1;
            }
            if source[rest..].starts_with('{') {
                let mut depth = 0;
                let mut end = rest;
                let mut in_string = false;
                while end < source.len() {
                    let byte = source.as_bytes()[end];
                    if in_string {
                        if byte == b'\\' {
                            end += 1;
                        } else if byte == b'"' {
                            in_string = false;
                        }
                    } else if byte == b'"' {
                        in_string = true;
                    } else if byte == b'{' {
                        depth += 1;
                    } else if byte == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            end += 1;
                            break;
                        }
                    }
                    end += 1;
                }
                blank_range(&mut blanked, attribute, end);
                search_from = end;
                continue;
            }
            search_from = rest;
            continue;
        }
        if let Some(body) = source[cursor..].find('{') {
            let semi = source[cursor..].find(';');
            if semi.is_some_and(|position| position < body) {
                search_from = cursor + semi.unwrap() + 1;
                continue;
            }
            let mut depth = 0;
            let mut end = cursor + body;
            while end < source.len() {
                match source.as_bytes()[end] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            end += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                end += 1;
            }
            blank_range(&mut blanked, attribute, end);
            search_from = end;
            continue;
        }
        search_from = cursor;
    }
    String::from_utf8(blanked).expect("空白化は改行を保つ")
}

fn collect_japanese_entries() -> Vec<String> {
    let mut files = Vec::new();
    collect_rs_files(&source_root(), &mut files);
    files.sort();
    let mut entries = Vec::new();
    for file in files {
        if is_glossary_file(&file) || is_csv_input_file(&file) {
            continue;
        }
        let relative = file.trim_prefix(source_root());
        if is_test_code_path(relative) {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("ソースを読める");
        let lines: Vec<&str> = source.lines().collect();
        let blanked = blank_cfg_test_regions(&source);
        for (literal, line) in string_literals_with_lines(&blanked) {
            if !contains_japanese(&literal) {
                continue;
            }
            if lines
                .get(line.saturating_sub(1))
                .is_some_and(|text| is_delivery_excluded_line(text))
            {
                continue;
            }
            entries.push(format!(
                "{}\t{}",
                relative.to_string_lossy().replace('\\', "/"),
                literal
            ));
        }
    }
    entries.sort();
    entries
}

fn collect_missing_entries() -> Vec<String> {
    let mut files = Vec::new();
    collect_rs_files(&source_root(), &mut files);
    files.sort();
    let mut entries = Vec::new();
    for file in files {
        if is_glossary_file(&file) || is_csv_input_file(&file) {
            continue;
        }
        let relative = file.trim_prefix(source_root());
        if is_test_code_path(relative) {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("ソースを読める");
        let blanked = blank_cfg_test_regions(&source);
        for (literal, _) in string_literals_with_lines(&blanked) {
            if !literal.contains(MISSING) {
                continue;
            }
            entries.push(format!(
                "{}\t{}",
                relative.to_string_lossy().replace('\\', "/"),
                literal
            ));
        }
    }
    entries.sort();
    entries
}

/// 禁止語の当たり判定。「受取」は分配金コースの「受取型」を除く。
/// 「損益」は単独だけを止め評価損益・実現損益の複合語は通す
fn is_forbidden_hit(literal: &str, term: &str) -> bool {
    match term {
        "受取" => literal.replace("受取型", "").contains(term),
        "損益" => literal
            .replace("評価損益", "")
            .replace("実現損益", "")
            .contains(term),
        _ => literal.contains(term),
    }
}

#[test]
fn forbidden_terms_are_not_used_outside_the_glossary() {
    let mut files = Vec::new();
    collect_rs_files(&source_root(), &mut files);
    let mut found = Vec::new();
    for file in files {
        if is_glossary_file(&file) || is_csv_input_file(&file) {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("ソースを読める");
        for literal in string_literals(&source) {
            for (term, current) in FORBIDDEN_TERMS {
                if is_forbidden_hit(&literal, term) {
                    found.push(format!(
                        "{}: 「{term}」→ 現在の用語は「{current}」/ 該当: {literal}",
                        file.display()
                    ));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "統一前の語が用語集の外に残っています:\n{}",
        found.join("\n")
    );
}

#[test]
fn glossary_builds_counts_and_placeholders() {
    assert_eq!(count(4), "4件");
    assert_eq!(count(0), "0件");
    assert_eq!(count(1_000_000), "1000000件");
    assert_eq!(search_placeholder("銘柄名・コード"), "銘柄名・コードで検索");
    assert!(search_placeholder(ASSET_SEARCH_TARGET).ends_with("で検索"));
    assert!(search_placeholder(ASSET_SEARCH_TARGET).chars().count() <= 15);
    assert_eq!(group_count("2026年10月", 3), "2026年10月 · 3件");
    assert_eq!(composition_others(3), "ほか3件");
    assert_eq!(composition_others(67), "ほか67件");
    assert_eq!(stock_links_more(8), "その他のサイト(8)");
}

#[test]
fn unavailable_text_distinguishes_scenes() {
    assert_eq!(unavailable_text(UnavailableKind::OutOfScope), "対象外");
    assert_eq!(
        unavailable_text(UnavailableKind::Unavailable),
        "取得できません"
    );
    assert_eq!(unavailable_text(UnavailableKind::Unassigned), "未設定");
    assert_eq!(unavailable_text(UnavailableKind::NoDividend), "無配");
}

#[test]
fn account_notes_cover_all_badges() {
    assert!(account_note(ACCOUNT_SPECIFIC).contains("特定"));
    assert!(account_note(ACCOUNT_GENERAL).contains("一般"));
    assert!(account_note(ACCOUNT_SPECIFIC_GENERAL).contains("合算"));
    assert!(account_note(ACCOUNT_OLD_NISA).contains("旧NISA"));
    assert!(account_note(ACCOUNT_NISA_GROWTH).contains("NISA成長"));
    assert!(account_note(ACCOUNT_NISA_TSUMITATE).contains("NISAつみたて"));
}

#[test]
fn date_role_notes_keep_headings() {
    assert_eq!(unavailable_text(UnavailableKind::Pending), "取得中…");
}

#[test]
fn no_japanese_literals_outside_glossary() {
    let mut actual = collect_japanese_entries();
    actual.sort();
    assert!(
        actual.is_empty(),
        "用語集の外に日本語の直書きがあります。ui/labels.rs に移してください:\n{}",
        actual.join("\n")
    );
}

#[test]
fn no_missing_placeholder_outside_glossary() {
    let actual = collect_missing_entries();
    assert!(
        actual.is_empty(),
        "値なし表示は labels::MISSING を使ってください:\n{}",
        actual.join("\n")
    );
}

#[test]
fn forbidden_hits_allow_compound_terms_only() {
    assert!(!is_forbidden_hit("評価損益", "損益"));
    assert!(!is_forbidden_hit("実現損益", "損益"));
    assert!(is_forbidden_hit("損益", "損益"));
    assert!(!is_forbidden_hit("受取型", "受取"));
    assert!(is_forbidden_hit("受取", "受取"));
}

#[test]
fn detects_japanese_string_literals() {
    let source = "//! コメントの日本語は数えない\nlet title = \"設定\";\nlet code = 'a';\nlet lifetime = \"x\";\nlet raw = r#\"検索\"#;\nlet plain = \"plain\";\n";
    let found: Vec<String> = string_literals_with_lines(source)
        .into_iter()
        .filter(|(value, _)| contains_japanese(value))
        .map(|(value, _)| value)
        .collect();
    assert_eq!(found, vec!["設定".to_string(), "検索".to_string()]);
    assert!(!contains_japanese("— … ⋯ ›"));
    assert!(!contains_japanese("plain"));
}

#[test]
fn excludes_test_and_delivery_noise() {
    assert!(is_test_code_path(Path::new("ui/badge/tests.rs")));
    assert!(is_test_code_path(Path::new("features/home/view/tests.rs")));
    assert!(is_test_code_path(Path::new(
        "features/receipts/tests/suite.rs"
    )));
    assert!(is_test_code_path(Path::new("testing/receipts.rs")));
    assert!(!is_test_code_path(Path::new("features/settings.rs")));
    assert!(is_csv_input_file(&source_root().join("csv_input.rs")));
    assert!(!is_csv_input_file(
        &source_root().join("features/settings.rs")
    ));
    assert!(is_delivery_excluded_line(
        "web_sys::console::warn_2(&JsValue::from_str(\"失敗\"), &error);"
    ));
    assert!(is_delivery_excluded_line(
        "let name = find(role).expect(\"列が設定に存在する\");"
    ));
    assert!(!is_delivery_excluded_line("let title = \"設定\";"));
    let source = "#[cfg(test)]\nmod tests {\n    let title = \"設定\";\n}\nlet body = \"表示\";\n";
    let blanked = blank_cfg_test_regions(source);
    let found: Vec<String> = string_literals_with_lines(&blanked)
        .into_iter()
        .filter(|(value, _)| contains_japanese(value))
        .map(|(value, _)| value)
        .collect();
    assert_eq!(found, vec!["表示".to_string()]);
}

#[test]
fn csv_manage_count_uses_same_unit_as_saved_cells() {
    assert!(CSV_MANAGE_COL_COUNT.contains("件"));
    assert!(!CSV_MANAGE_COL_COUNT.contains("行数"));
    assert!(count(22).contains("件"));
}

#[test]
fn filtered_count_shows_only_numbers() {
    assert_eq!(filtering_count(1, 2), "1件 / 2件");
    assert_eq!(filtering_count(15, 30), "15件 / 30件");
}

#[test]
fn tab_with_count_shows_label_and_count() {
    assert_eq!(tab_with_count("すべて", 72), "すべて 72件");
    assert_eq!(tab_with_count("配当金", 0), "配当金 0件");
}

#[test]
fn composition_basis_note_names_total_without_ratio() {
    assert_eq!(composition_basis_note(MARKET_VALUE), "評価額の合計 ");
    assert_eq!(
        composition_basis_note(ANNUAL_EXPECTED_DIVIDEND),
        "年間予想配当(税引前)の合計 "
    );
}

#[test]
fn amount_unit_row_names_summary_only_scope() {
    assert!(SETTINGS_AMOUNT_UNIT.contains("集計"));
}

#[test]
fn operation_log_section_names_delete_and_logout() {
    assert!(OPERATION_LOG_SECTION.contains("削除"));
    assert!(OPERATION_LOG_SECTION.contains("ログアウト"));
    assert!(OPERATION_LOG_EMPTY.contains(OPERATION_LOG_SECTION));
}

#[test]
fn operation_log_count_shows_what_was_affected() {
    assert!(operation_log_count("csv_delete", 22).contains("削除"));
    assert!(operation_log_count("csv_delete", 22).contains("行"));
    assert!(operation_log_count("logout_all", 3).contains("ログアウト"));
    assert!(operation_log_count("device_revoke", 1).contains("解除"));
    assert!(!operation_log_count("logout_all", 3).contains("台"));
    assert!(!operation_log_count("device_revoke", 1).contains("台"));
    assert_ne!(
        operation_log_count("csv_delete", 22),
        operation_log_count("logout_all", 22)
    );
}

#[test]
fn danger_buttons_tell_what_will_be_deleted() {
    let actions = [
        SETTINGS_DELETE_DIVIDEND_ACTION,
        SETTINGS_DELETE_STOCK_ACTION,
        SETTINGS_DELETE_FUND_ACTION,
        SETTINGS_DELETE_ASSETS_ACTION,
        SETTINGS_DELETE_ACCOUNT_ACTION,
    ];
    for action in actions {
        assert!(action.contains("削除"));
        assert!(action.contains("（確認あり）"));
    }
    let mut sorted = actions.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), actions.len());
}

#[test]
fn partial_error_lists_missing_summaries() {
    assert_eq!(home_partial_error(&[]), HOME_PARTIAL_ERROR);
    let single = home_partial_error(&[DOMESTIC_STOCK]);
    assert!(single.contains(HOME_PARTIAL_ERROR.trim_end_matches('。')));
    assert!(single.contains(DOMESTIC_STOCK));
    let both = home_partial_error(&[DOMESTIC_STOCK, MUTUAL_FUND]);
    assert!(both.contains(DOMESTIC_STOCK));
    assert!(both.contains(MUTUAL_FUND));
    assert!(both.contains(TAG_SEPARATOR));
}

#[test]
fn price_as_of_omits_unknown_dates_and_tracks_the_price_day() {
    assert_eq!(super::price_as_of(None), "");
    let date = "2026-12-25";
    assert!(super::price_as_of(Some(date)).contains(&shared::format::format_price_date(date)));
}
