/// `DATABASE_URL` の `sslmode` に応じた TLS 検証方針（libpq と同じ意味）。
/// Supabase の Session pooler は独自 CA のチェーンを提示するため、OS の
/// 信頼ストアだけでは検証できない。検証する運用ではダッシュボード配布の
/// CA を `sslrootcert` で足し、できない運用では `sslmode=require` を選ぶ。
#[derive(Debug, PartialEq)]
pub(crate) enum TlsMode {
    /// `disable`・`prefer`・未指定。システムルートで検証する（従来通り）
    System,
    /// `verify-ca`・`verify-full`。システムルートに加え `sslrootcert` の CA も信頼する
    WithExtraCa(String),
    /// `require`。libpq と同じく暗号化のみで検証はしない
    Unverified,
}

/// `sslmode` は後勝ち（tokio-postgres の上書きと同じ向き）
pub(crate) fn tls_mode_from_url(url: &str) -> Result<TlsMode, String> {
    let parsed =
        url::Url::parse(url).map_err(|_| "DATABASE_URL の解析に失敗しました".to_string())?;
    let mut sslmode = "prefer";
    let mut sslrootcert = None;
    for (key, value) in parsed.query_pairs() {
        if key == "sslmode" {
            sslmode = match value.as_ref() {
                "disable" | "prefer" => "prefer",
                "require" => "require",
                "verify-ca" | "verify-full" => "verify",
                _ => continue,
            };
        } else if key == "sslrootcert" && !value.is_empty() {
            sslrootcert = Some(value.into_owned());
        }
    }
    match sslmode {
        "require" => Ok(TlsMode::Unverified),
        "verify" => sslrootcert.map_or_else(
            || Err("sslmode=verify-ca/verify-full には sslrootcert が必要です".to_string()),
            |path| Ok(TlsMode::WithExtraCa(path)),
        ),
        _ => Ok(TlsMode::System),
    }
}

/// PEM ファイルから証明書をすべて読み込む（Dashboard 配布の CA など複数入りに対応）
fn load_pem_certs(path: &str) -> Result<Vec<native_tls::Certificate>, String> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";

    let bytes = std::fs::read(path)
        .map_err(|e| format!("sslrootcert の CA ファイルを読み込めませんでした: {e}"))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| "sslrootcert の CA ファイルが PEM 形式ではありません".to_string())?;
    let mut certs = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find(BEGIN) {
        let after_begin = start + BEGIN.len();
        let end = rest[after_begin..]
            .find(END)
            .map(|i| after_begin + i + END.len())
            .ok_or_else(|| "sslrootcert の CA ファイルが PEM 形式ではありません".to_string())?;
        certs.push(
            native_tls::Certificate::from_pem(&rest.as_bytes()[start..end])
                .map_err(|e| format!("sslrootcert の CA 証明書を読み込めませんでした: {e}"))?,
        );
        rest = &rest[end..];
    }
    if certs.is_empty() {
        return Err("sslrootcert の CA ファイルに証明書が含まれていません".to_string());
    }
    Ok(certs)
}

pub(crate) fn build_tls_connector(
    mode: &TlsMode,
) -> Result<postgres_native_tls::MakeTlsConnector, String> {
    let mut builder = native_tls::TlsConnector::builder();
    match mode {
        TlsMode::System => {}
        TlsMode::WithExtraCa(path) => {
            for cert in load_pem_certs(path)? {
                builder.add_root_certificate(cert);
            }
        }
        TlsMode::Unverified => {
            builder.danger_accept_invalid_certs(true);
        }
    }
    let connector = builder
        .build()
        .map_err(|e| format!("TLS コネクタの初期化に失敗しました: {e}"))?;
    Ok(postgres_native_tls::MakeTlsConnector::new(connector))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_tls_mode_from_url_defaults_to_system() {
        // 未指定・prefer・disable は従来通りシステムルートで検証する
        for url in [
            "postgres://localhost/db",
            "postgres://localhost/db?sslmode=prefer",
            "postgres://localhost/db?sslmode=disable",
        ] {
            assert_eq!(tls_mode_from_url(url).unwrap(), TlsMode::System);
        }
    }

    #[test]
    fn test_tls_mode_from_url_require_skips_verification() {
        // require は libpq と同じく暗号化のみで検証はしない
        let mode = tls_mode_from_url("postgres://localhost/db?sslmode=require").unwrap();
        assert_eq!(mode, TlsMode::Unverified);
    }

    #[test]
    fn test_tls_mode_from_url_verify_needs_rootcert() {
        // verify-ca/verify-full は sslrootcert なしでは構築できない
        for mode in ["verify-ca", "verify-full"] {
            let err =
                tls_mode_from_url(&format!("postgres://localhost/db?sslmode={mode}")).unwrap_err();
            assert!(err.contains("sslrootcert"), "案内がない: {err}");
        }
        let mode = tls_mode_from_url(
            "postgres://localhost/db?sslmode=verify-full&sslrootcert=/tmp/ca.crt",
        )
        .unwrap();
        assert_eq!(mode, TlsMode::WithExtraCa("/tmp/ca.crt".to_string()));
    }

    #[test]
    fn test_tls_mode_from_url_last_sslmode_wins() {
        // 複数指定は後勝ち（tokio-postgres の上書きと同じ向き）
        let mode =
            tls_mode_from_url("postgres://localhost/db?sslmode=disable&sslmode=require").unwrap();
        assert_eq!(mode, TlsMode::Unverified);
    }

    #[test]
    fn test_build_tls_connector_system_and_unverified() {
        assert!(build_tls_connector(&TlsMode::System).is_ok());
        assert!(build_tls_connector(&TlsMode::Unverified).is_ok());
    }

    #[test]
    fn test_build_tls_connector_with_extra_ca() {
        // 存在しない CA ファイルは失敗する
        let Err(err) = build_tls_connector(&TlsMode::WithExtraCa(
            "/tmp/shoken-test-ca-missing-1586.pem".to_string(),
        )) else {
            panic!("存在しない CA ファイルで構築できた")
        };
        assert!(err.contains("sslrootcert"), "案内がない: {err}");

        // PEM でない中身は失敗する
        let bad =
            std::env::temp_dir().join(format!("shoken-test-ca-bad-{}.pem", std::process::id()));
        std::fs::write(&bad, "not a certificate").unwrap();
        let Err(err) =
            build_tls_connector(&TlsMode::WithExtraCa(bad.to_string_lossy().into_owned()))
        else {
            panic!("PEM でない中身で構築できた")
        };
        assert!(err.contains("sslrootcert"), "案内がない: {err}");
        let _ = std::fs::remove_file(&bad);

        // 正しい PEM はシステムルートに足して構築できる（使い捨ての自己署名 CA）
        let good =
            std::env::temp_dir().join(format!("shoken-test-ca-good-{}.pem", std::process::id()));
        std::fs::write(&good, TEST_CA_PEM).unwrap();
        assert!(
            build_tls_connector(&TlsMode::WithExtraCa(good.to_string_lossy().into_owned())).is_ok()
        );
        let _ = std::fs::remove_file(&good);
    }

    /// 使い捨ての自己署名テスト CA（openssl で生成、有効期限 2 日）。
    /// `Certificate::from_pem` の解析に通ることだけを見る
    const TEST_CA_PEM: &str = "-----BEGIN CERTIFICATE-----\n\
        MIIDEzCCAfugAwIBAgIUIBz8scoCMzzPsh3HSvpELBwAMF4wDQYJKoZIhvcNAQEL\n\
        BQAwGTEXMBUGA1UEAwwOc2hva2VuLXRlc3QtY2EwHhcNMjYxMDI4MjMzOTA5WhcN\n\
        MjYxMDMwMjMzOTA5WjAZMRcwFQYDVQQDDA5zaG9rZW4tdGVzdC1jYTCCASIwDQYJ\n\
        KoZIhvcNAQEBBQADggEPADCCAQoCggEBAKoEaGxyCdyxdx5O+Cd9p3Ys/ER1RYio\n\
        w5G+5NZ+o8Vxp47bk/N60hfJTQGz3Bc3iuuh+w/Rgm2i+owSNYbHiqViEb2BkgIF\n\
        Em4Y96kFpOvfMwAjd0LlGn+aTQoKU7lqdqMvqYxFdySGgtmad3P1bsCofpJfWOdS\n\
        IvxfGp5goH06Crts6tWM7A8j2F4vr3cln1UgJeHT91UKByJPES0TwANz8rxaki9M\n\
        HbgFJ+wYkdpDkkwdyCbQx7QKFF28hDBMwdThHD+CvM5tu4DlRQ8MfIV/GxtIXlOX\n\
        lMVXMkOg1zG5HWxoEMfcALEtZMukHWUt7ggbOcDfq2pUtwdFzvm8A0UCAwEAAaNT\n\
        MFEwHQYDVR0OBBYEFNGgY9wHQEWMw9DTqZPvFoLw6Q8YMB8GA1UdIwQYMBaAFNGg\n\
        Y9wHQEWMw9DTqZPvFoLw6Q8YMA8GA1UdEwEB/wQFMAMBAf8wDQYJKoZIhvcNAQEL\n\
        BQADggEBADWjU80ah5BcOZbUGjHNeyIQ8mgeNMn05bOQaTNfaF4ZjGal+dgj1cse\n\
        JKdbdreB0AEKppCEXdnqqmeGsamSzSk9dXtl7GqLTx0kTxa5FnVWR9kd/LYxwBp0\n\
        WbPQM5abzNTOU7TAA258V/liOVhYyHhsrSHbTOzz8RVW+JYH5jNLKsRbRWZ02SSs\n\
        TU//hxMb9s/E0EQZDZl2jGxEb56v46DJKktyn8j2ojiFytO5pbghrMCxpyjiLd1r\n\
        rmOdokpUgEQ+Wq6CGpi/eq0nGNKhttl93bTloFtwl9RXjt6ulxfWQRW2p1gNkli+\n\
        AduEulXqlyfrNc8aTQd0G7sfCdCHPMo=\n\
        -----END CERTIFICATE-----\n";
}
