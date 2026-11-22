use url::Url;

/// `tokio_postgres::Config` へ渡す前に `channel_binding`・`sslrootcert` の
/// query parameter を除去し、`sslmode=verify-ca/verify-full` を `require` に
/// 読み替える（tokio-postgres が解釈できない値を先に正規化する。検証の有無は
/// `tls_mode_from_url` が決め、ここでは TLS を必須にすることだけ伝える）。
/// 上記がなければ入力文字列をそのまま返す。
/// 保持する query pair は raw 文字列を再利用し percent-encoding を変換しない。
pub(crate) fn sanitize_database_url(url: &str) -> Result<String, String> {
    let parsed = Url::parse(url).map_err(|_| "DATABASE_URL の解析に失敗しました".to_string())?;

    if !parsed.query_pairs().any(|(k, v)| {
        k == "channel_binding"
            || k == "sslrootcert"
            || (k == "sslmode" && (v == "verify-ca" || v == "verify-full"))
    }) {
        return Ok(url.to_string());
    }

    // raw pair と decoded pair を zip し、decoded key が除去・読替対象の raw pair を処理する
    let filtered_query = parsed.query().map_or_default(|q| {
        let raw_pairs: Vec<&str> = q.split('&').collect();
        let decoded_pairs: Vec<_> = parsed.query_pairs().collect();
        raw_pairs
            .iter()
            .zip(decoded_pairs.iter())
            .filter_map(|(raw, (k, v))| {
                if k == "channel_binding" || k == "sslrootcert" {
                    None
                } else if k == "sslmode" && (v == "verify-ca" || v == "verify-full") {
                    Some("sslmode=require")
                } else {
                    Some(*raw)
                }
            })
            .collect::<Vec<_>>()
            .join("&")
    });

    let fragment = parsed.fragment().map_or_default(|f| format!("#{f}"));
    let base = url.find('?').map_or(url, |pos| &url[..pos]);
    if filtered_query.is_empty() {
        Ok(format!("{base}{fragment}"))
    } else {
        Ok(format!("{base}?{filtered_query}{fragment}"))
    }
}

pub(crate) fn validate_database_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("DATABASE_URL が空です".to_string());
    }
    let lower = url.to_lowercase();
    if !lower.starts_with("postgres://") && !lower.starts_with("postgresql://") {
        return Err(
            "DATABASE_URL のスキームが不正です（postgres:// または postgresql:// が必要です）"
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_database_url_valid() {
        assert!(validate_database_url("postgres://user:password@localhost/db").is_ok());
        assert!(validate_database_url("postgresql://user:password@localhost/db").is_ok());
        assert!(validate_database_url("POSTGRES://localhost/db").is_ok());
    }

    #[test]
    fn test_sanitize_database_url_removes_only_channel_binding_param() {
        // channel_binding だけを除去し、query が空になる
        let url = "postgres://localhost/db?channel_binding=require";
        let sanitized = sanitize_database_url(url).unwrap();
        let parsed = url::Url::parse(&sanitized).unwrap();
        let params: Vec<_> = parsed.query_pairs().collect();
        assert!(
            params.iter().all(|(k, _)| k != "channel_binding"),
            "channel_binding が残っている"
        );
        assert!(
            parsed.query().is_none_or(str::is_empty),
            "query が空でない: {:?}",
            parsed.query()
        );
    }

    #[test]
    fn test_sanitize_database_url_preserves_other_params() {
        // sslmode など他の query parameter は保持する
        let url = "postgres://localhost/db?sslmode=require&channel_binding=require";
        let sanitized = sanitize_database_url(url).unwrap();
        let parsed = url::Url::parse(&sanitized).unwrap();
        let params: Vec<_> = parsed.query_pairs().collect();
        assert!(
            params.iter().any(|(k, _)| k == "sslmode"),
            "sslmode が除去されている"
        );
        assert!(
            params.iter().all(|(k, _)| k != "channel_binding"),
            "channel_binding が残っている"
        );
    }

    #[test]
    fn test_sanitize_database_url_preserves_percent_encoding() {
        // %20 が + などに変換されず raw encoding のまま保持される
        let url =
            "postgres://localhost/db?application_name=shoken%20backend&channel_binding=require";
        let sanitized = sanitize_database_url(url).unwrap();
        assert!(
            sanitized.contains("application_name=shoken%20backend"),
            "%20 が + などに変換されている"
        );
        assert!(
            !sanitized.contains("channel_binding"),
            "channel_binding が残っている"
        );
    }

    #[test]
    fn test_sanitize_database_url_no_change_without_channel_binding() {
        // channel_binding がない URL は入力文字列をそのまま返す
        let url = "postgres://localhost/db?sslmode=require&application_name=shoken%20backend";
        let sanitized = sanitize_database_url(url).unwrap();
        assert!(sanitized == url, "入力文字列が変化した");
    }

    #[test]
    fn test_sanitize_database_url_removes_percent_encoded_key() {
        // decoded key が channel_binding になる percent-encoded raw key も除去される
        // %5F は '_' なので channel%5Fbinding は channel_binding に decode される
        let url = "postgres://localhost/db?channel%5Fbinding=require&sslmode=require";
        let sanitized = sanitize_database_url(url).unwrap();
        assert!(
            !sanitized.contains("channel"),
            "percent-encoded channel_binding key が残っている"
        );
        assert!(
            sanitized.contains("sslmode=require"),
            "sslmode が除去されている"
        );
    }

    #[test]
    fn test_sanitize_database_url_preserves_fragment() {
        // fragment は channel_binding 除去後も保持される
        let url = "postgres://localhost/db?sslmode=require&channel_binding=require#frag";
        let sanitized = sanitize_database_url(url).unwrap();
        assert!(sanitized.ends_with("#frag"), "fragment が消えている");
        assert!(
            !sanitized.contains("channel_binding"),
            "channel_binding が残っている"
        );
        assert!(
            sanitized.contains("sslmode=require"),
            "sslmode が除去されている"
        );
    }

    #[test]
    fn test_sanitize_database_url_invalid_url_error_safe() {
        // invalid URL のエラーに URL 本体・user・password・host を含まない
        let err = sanitize_database_url("not-a-valid-url").unwrap_err();
        assert!(
            !err.contains("not-a-valid-url"),
            "エラーに URL 値を含めない: {err}"
        );
    }

    #[test]
    fn test_sanitize_database_url_removes_sslrootcert() {
        // sslrootcert は tokio-postgres が解釈できないため除去する
        let url = "postgres://localhost/db?sslmode=require&sslrootcert=/tmp/ca.crt";
        let sanitized = sanitize_database_url(url).unwrap();
        assert!(
            !sanitized.contains("sslrootcert"),
            "sslrootcert が残っている"
        );
        assert!(
            sanitized.contains("sslmode=require"),
            "sslmode が除去されている"
        );
    }

    #[test]
    fn test_sanitize_database_url_rewrites_verify_sslmode() {
        // tokio-postgres が解釈できない verify-ca/verify-full は require に読み替える
        for mode in ["verify-ca", "verify-full"] {
            let url = format!("postgres://localhost/db?sslmode={mode}&application_name=a#frag");
            let sanitized = sanitize_database_url(&url).unwrap();
            assert!(
                sanitized.contains("sslmode=require"),
                "読み替えられていない: {sanitized}"
            );
            assert!(!sanitized.contains(mode), "元の値が残っている");
            assert!(
                sanitized.contains("application_name=a"),
                "他の parameter が消えている"
            );
            assert!(sanitized.ends_with("#frag"), "fragment が消えている");
        }
    }
}
