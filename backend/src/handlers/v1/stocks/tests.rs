use validator::Validate;
use {
    super::*,
    crate::state::Secrets,
    axum::{
        Router,
        body::Body,
        http::{Request, StatusCode},
    },
    serde_json::Value,
    std::sync::Arc,
    time::Date,
    tower::ServiceExt,
};

const BODY_LIMIT: usize = 1024 * 1024;

async fn setup_test_db() -> (crate::db::Db, impl Drop) {
    let (pool, node) = crate::test_db::start_test_pool().await;

    crate::db::query(
        r"INSERT INTO stock (date, code, name, market_category, industry_category_33, industry_category_17, size_category) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        vec![
            crate::db::Bind::from(Date::from_calendar_date(2025, time::Month::try_from(3).unwrap(), 24).unwrap()),
            crate::db::Bind::from("9931"),
            crate::db::Bind::from("テスト株式会社"),
            crate::db::Bind::from("プライム"),
            crate::db::Bind::from(Some("情報・通信業".to_string())),
            crate::db::Bind::from(Some("情報通信".to_string())),
            crate::db::Bind::from(Some("大型株".to_string())),
        ],
    )
    .execute(&pool)
    .await
    .expect("テストデータ投入失敗");
    crate::db::query(
        r"INSERT INTO stock (date, code, name, market_category) VALUES (CURRENT_DATE, $1, $2, 'プライム')",
        vec![
            crate::db::Bind::from("AB12"),
            crate::db::Bind::from("架空エービー"),
        ],
    )
    .execute(&pool)
    .await
    .expect("英字コードのテストデータ投入失敗");
    crate::db::query(
        r"INSERT INTO stock (date, code, name, market_category) VALUES (CURRENT_DATE, $1, $2, 'プライム')",
        vec![
            crate::db::Bind::from("AB99"),
            crate::db::Bind::from("株式会社ＡＢ12"),
        ],
    )
    .execute(&pool)
    .await
    .expect("名前一致のテストデータ投入失敗");

    (pool, node)
}

fn setup_test_app(pool: &crate::db::Db) -> Router {
    crate::handlers::v1::stock_search_routes().with_state(crate::AppState {
        pool: pool.clone(),
        secrets: Arc::new(Secrets {
            jquants_api_key: None,
            google_client_id: None,
            google_client_secret: None,
            frontend_url: "http://localhost:8080".to_string(),
            gmail_user: None,
            gmail_app_password: None,
        }),
        config: Arc::new(crate::config::Config::default()),
        google_oauth: None,
        jquants_client: None,
    })
}

#[tokio::test]
async fn candidate_search_rejects_invalid_query_and_limit() {
    let pool = crate::db::connect_pool_lazy("postgresql://postgres:postgres@localhost/postgres", 1)
        .unwrap();
    let app = setup_test_app(&pool);
    let too_long = format!("query={}", "a".repeat(101));
    for query in [
        "query=",
        "query=99&limit=0",
        "query=99&limit=101",
        "query=99&limit=-1",
        &too_long,
    ] {
        let uri = format!("/api/v1/stocks/search?{query}");
        let response = call(app.clone(), "GET", &uri, None).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        // 抽出失敗でもJSONのErrorResponseを返す
        let body = read_json(response).await;
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|message| !message.is_empty()),
            "{uri} はJSONのエラーを返す"
        );
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn candidate_search_matches_partial_names_and_code_prefixes() {
    let (pool, _node) = setup_test_db().await;
    crate::db::query(
        "INSERT INTO stock (date, code, name, market_category)
         SELECT CURRENT_DATE, code, name, 'プライム' FROM (VALUES
            ('9930', '東西テストＡ%_'), ('9932', '南北テストＡXY'), ('9999', '架空工業'),
            ('8993', '中部食品'), ('AA01', 'ＡＢ12工業')
         ) AS fixtures(code, name)
         UNION ALL
         SELECT CURRENT_DATE, code::text, '架空候補', 'スタンダード'
         FROM generate_series(9900, 9929) AS code",
        vec![],
    )
    .execute(&pool)
    .await
    .unwrap();
    let app = setup_test_app(&pool);
    for (query, limit, expected, total) in [
        (
            "%E3%83%86%E3%82%B9%E3%83%88",
            "&limit=2",
            vec!["9931", "9930"],
            3,
        ),
        ("993", "", vec!["9930", "9931", "9932"], 3),
        ("ab12", "", vec!["AB12", "AA01", "AB99"], 3),
        ("ａＢ12", "", vec!["AA01", "AB99"], 2),
        ("A%25_", "", vec!["9930"], 1),
        ("99%25", "", vec![], 0),
        ("9998", "", vec![], 0),
    ] {
        let uri = format!("/api/v1/stocks/search?query={query}{limit}");
        let response = call(app.clone(), "GET", &uri, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        let result = read_json(response).await;
        let codes: Vec<_> = result["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, expected);
        assert_eq!(result["total"], total);
        assert_eq!(result["truncated"], total > codes.len());
    }
    let response = call(app, "GET", "/api/v1/stocks/search?query=99", None).await;
    assert_eq!(response.status(), StatusCode::OK);
    let result = read_json(response).await;
    assert_eq!(result["total"], 34);
    assert_eq!(result["truncated"], true);
    let items = result["items"].as_array().unwrap();
    assert_eq!(items.len(), 20);
    assert_eq!(items[0]["code"], "9900");
    assert_eq!(items[19]["code"], "9919");
}

async fn call(
    app: Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> axum::response::Response {
    let (body, content_type) = body.map_or_else(
        || (Body::empty(), None),
        |payload| (Body::from(payload.to_string()), Some("application/json")),
    );
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(value) = content_type {
        request = request.header("content-type", value);
    }

    app.oneshot(request.body(body).unwrap()).await.unwrap()
}

async fn read_json(response: axum::response::Response) -> Value {
    serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), BODY_LIMIT)
            .await
            .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn test_search_stock() {
    let (pool, _node) = setup_test_db().await;
    let app = setup_test_app(&pool);

    let response = call(app.clone(), "GET", "/api/v1/stocks?query=9931", None).await;
    assert_eq!(response.status(), StatusCode::OK);

    let stock = read_json(response).await;
    assert_eq!(
        (stock["code"].as_str(), stock["name"].as_str()),
        (Some("9931"), Some("テスト株式会社"))
    );

    // 英字コードは保存値(半角大文字)で照合する。全角化したままでは一致しない
    for (uri, expected) in [
        ("/api/v1/stocks?query=AB12", ("AB12", "架空エービー")),
        ("/api/v1/stocks?query=ab12", ("AB12", "架空エービー")),
        ("/api/v1/stocks?query=ａＢ12", ("AB99", "株式会社ＡＢ12")),
        ("/api/v1/stocks?query=b12", ("AB99", "株式会社ＡＢ12")),
    ] {
        let response = call(app.clone(), "GET", uri, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        let stock = read_json(response).await;
        assert_eq!(
            (stock["code"].as_str(), stock["name"].as_str()),
            (Some(expected.0), Some(expected.1))
        );
    }

    for (uri, expected_status) in [
        ("/api/v1/stocks?query=テスト", StatusCode::OK),
        ("/api/v1/stocks?query=9999", StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            call(app.clone(), "GET", uri, None).await.status(),
            expected_status
        );
    }
}

#[test]
fn test_stock_search_query_validation_bounds() {
    // 正常系: 1文字と100文字は通る
    assert!(
        StockSearchQuery {
            query: "7".to_string(),
        }
        .validate()
        .is_ok()
    );
    assert!(
        StockSearchQuery {
            query: "あ".repeat(100),
        }
        .validate()
        .is_ok()
    );
    // 異常系: 空文字と101文字は落ちる
    assert!(
        StockSearchQuery {
            query: String::new(),
        }
        .validate()
        .is_err()
    );
    assert!(
        StockSearchQuery {
            query: "あ".repeat(101),
        }
        .validate()
        .is_err()
    );
}

#[tokio::test]
async fn test_search_stock_rejects_empty_query() {
    let pool = crate::db::connect_pool_lazy("postgresql://postgres:postgres@localhost/postgres", 1)
        .unwrap();
    let app = setup_test_app(&pool);

    assert_eq!(
        call(app, "GET", "/api/v1/stocks?query=", None)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn test_search_stock_rejects_too_long_query() {
    let pool = crate::db::connect_pool_lazy("postgresql://postgres:postgres@localhost/postgres", 1)
        .unwrap();
    let app = setup_test_app(&pool);

    // バリデーションは DB 問い合わせより先に行われるため、DB なしでも 400 が返る
    let uri = format!("/api/v1/stocks?query={}", "a".repeat(101));
    assert_eq!(
        call(app, "GET", &uri, None).await.status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn missing_query_returns_json_error_for_both_searches() {
    let pool = crate::db::connect_pool_lazy("postgresql://postgres:postgres@localhost/postgres", 1)
        .unwrap();
    let app = setup_test_app(&pool);

    for uri in ["/api/v1/stocks", "/api/v1/stocks/search"] {
        let response = call(app.clone(), "GET", uri, None).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        let body = read_json(response).await;
        assert!(
            body["error"]["message"]
                .as_str()
                .is_some_and(|message| !message.is_empty()),
            "{uri} はJSONのエラーを返す"
        );
    }
}

#[test]
fn candidates_query_shares_query_length_bounds() {
    for query in ["7".to_string(), "あ".repeat(100)] {
        assert!(validate_query(&query).is_ok());
    }
    for query in [String::new(), "あ".repeat(101)] {
        assert!(validate_query(&query).is_err());
    }
}
