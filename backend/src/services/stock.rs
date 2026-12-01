use crate::db::{Bind, Db};
use crate::errors::ApiError;
use crate::models::stock::{Stock, StockCandidates};
use crate::services::domain::search_filters;
use shared::normalize::normalize_security_code;

/// 検索クエリの半角英字を全角に統一する。
/// 銘柄マスタの名前は全角英字を含むため、ユーザー入力の半角を補正して
/// ヒット率を上げる
fn halfwidth_to_fullwidth(c: char) -> char {
    match c {
        'A'..='Z' => char::from_u32(c as u32 - 0x0041 + 0xFF21).unwrap_or(c),
        'a'..='z' => char::from_u32(c as u32 - 0x0061 + 0xFF41).unwrap_or(c),
        _ => c,
    }
}

struct CountedStock {
    stock: Stock,
    total: i64,
}

impl crate::db::FromRow for CountedStock {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            stock: Stock::from_row(row)?,
            total: row.try_get("total")?,
        })
    }
}

/// 上限を超える全件数があれば切り詰め表示にする
pub fn is_truncated(total: i64, limit: u16) -> bool {
    total > i64::from(limit)
}

fn candidate_patterns(query: &str) -> (String, String, String, String) {
    let name: String = query.chars().map(halfwidth_to_fullwidth).collect();
    let escaped_name = search_filters::escape_like_literal(&name);
    let code_pattern = format!("{}%", search_filters::escape_like_literal(query));
    let name_pattern = format!("%{escaped_name}%");
    let name_prefix = format!("{escaped_name}%");
    let exact_code = normalize_security_code(query);
    (code_pattern, name_pattern, exact_code, name_prefix)
}

pub async fn search_candidates(
    pool: &Db,
    query: &str,
    limit: u16,
) -> Result<StockCandidates, ApiError> {
    let (code_pattern, name_pattern, exact_code, name_prefix) = candidate_patterns(query);
    let rows = crate::db::query_as::<CountedStock>(
        r#"SELECT s.date, s.code, s.name, s.market_category, s.industry_category_33, s.industry_category_17,
                  s.size_category,
                  CASE WHEN sp.price_as_of IS NOT NULL THEN sp.current_price ELSE NULL END AS current_price,
                  sp.prev_close, sp.price_as_of, count(*) OVER () AS total
           FROM stock s LEFT JOIN security_prices sp ON sp.security_code = s.code
           WHERE s.code ILIKE $1 ESCAPE '\' OR s.name ILIKE $2 ESCAPE '\'
           ORDER BY CASE WHEN s.code = $3 THEN 0 ELSE 1 END,
                    CASE WHEN s.name ILIKE $4 ESCAPE '\' THEN 0 ELSE 1 END,
                    s.code LIMIT $5"#,
        vec![
            Bind::from(code_pattern),
            Bind::from(name_pattern),
            Bind::from(exact_code),
            Bind::from(name_prefix),
            Bind::from(i64::from(limit)),
        ],
    )
    .fetch_all(pool)
    .await?;
    let total = rows.first().map_or(0, |row| row.total);
    let truncated = is_truncated(total, limit);
    let items = rows.into_iter().map(|row| row.stock).collect();
    Ok(StockCandidates {
        items,
        total,
        truncated,
    })
}

pub async fn search(pool: &Db, query: &str) -> Result<Stock, ApiError> {
    // 保存値は半角英数字のためコード照合には全角化を使わない
    let code = normalize_security_code(query);
    let name: String = query.chars().map(halfwidth_to_fullwidth).collect();
    let escaped = search_filters::escape_like_pattern(&name);
    let stock = crate::db::query_as::<Stock>(
        // コード完全一致を名前部分一致より優先する
        r#"SELECT s.date, s.code, s.name, s.market_category,
                  s.industry_category_33, s.industry_category_17, s.size_category,
                  CASE WHEN sp.price_as_of IS NOT NULL THEN sp.current_price ELSE NULL END AS current_price,
                  sp.prev_close, sp.price_as_of
           FROM stock s LEFT JOIN security_prices sp ON sp.security_code = s.code
           WHERE s.code = $1 OR s.name ILIKE $2 ESCAPE '\'
           ORDER BY CASE WHEN s.code = $1 THEN 0 ELSE 1 END LIMIT 1"#,
        vec![Bind::from(code), Bind::from(escaped)],
    )
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)?;

    Ok(stock)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_is_truncated_only_when_total_exceeds_limit() {
        assert!(!is_truncated(0, 20));
        assert!(!is_truncated(20, 20));
        assert!(is_truncated(21, 20));
    }

    #[test]
    fn test_halfwidth_to_fullwidth() {
        for (input, expected) in [
            ('a', 'ａ'),
            ('z', 'ｚ'),
            ('A', 'Ａ'),
            ('Z', 'Ｚ'),
            ('1', '1'),
            ('!', '!'),
            ('あ', 'あ'),
        ] {
            assert_eq!(halfwidth_to_fullwidth(input), expected);
        }
    }

    #[test]
    fn test_candidate_patterns_escape_and_normalize() {
        let (code_pattern, name_pattern, exact_code, name_prefix) = candidate_patterns("ab12%_");
        assert_eq!(code_pattern, "ab12\\%\\_%");
        assert_eq!(name_pattern, "%ａｂ12\\%\\_%");
        assert_eq!(exact_code, "AB12%_");
        assert_eq!(name_prefix, "ａｂ12\\%\\_%");
        let (_, _, exact_code, _) = candidate_patterns(" 9905: 架空 ");
        assert_eq!(exact_code, "9905");
    }
}
