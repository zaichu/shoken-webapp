#![expect(
    clippy::expect_used,
    reason = "結合テストの補助関数は、失敗したらその場でテストを落とす"
)]

use backend::services::csv::pipeline::CsvImport;
use backend::{
    db::{self, Bind, Executor, run_migrations},
    models::common::PaginationParams,
    models::dividend::CreateDividendRequest,
    models::mutualfund::CreateMutualfundRequest,
    services::asset_balance as asset_balance_svc,
    services::dividend as dividend_svc,
    services::domain::bulk::{self, RowLimit},
    services::domain::search::search as domain_search,
    services::domestic_stock as domestic_stock_svc,
    services::mutualfund as mutualfund_svc,
};
use rust_decimal_macros::dec;
use shared::value::SecurityCode;
use time::Date;
mod common;

use common::*;

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "一続きの確認を1つのテストで順に読めるようにする"
)]
async fn service_coverage_all_domains() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    assert_eq!(
        domain_search::<mutualfund_svc::MutualfundDomain>(
            &pool,
            user_id,
            default_mutualfund_search_params(),
        )
        .await
        .expect("initial mutualfund list failed")
        .data,
        [] as [shared::domain::Mutualfund; 0]
    );
    let mutualfund_empty =
        mutualfund_svc::bulk_create(&pool, user_id, &[], RowLimit::new(i64::MAX))
            .await
            .expect("empty mutualfund bulk_create failed");
    assert_eq!(mutualfund_empty.inserted, 0);
    assert_eq!(mutualfund_empty.skipped, 0);

    let mutualfund_items = vec![
        make_mutualfund_item("テスト投信A"),
        make_mutualfund_item("テスト投信B"),
    ];
    let mutualfund_created =
        mutualfund_svc::bulk_create(&pool, user_id, &mutualfund_items, RowLimit::new(i64::MAX))
            .await
            .expect("mutualfund bulk_create failed");
    assert_eq!(mutualfund_created.inserted, 2);
    assert_eq!(mutualfund_created.skipped, 0);

    let mutualfund_uploaded = mutualfund_svc::MutualfundDomain::upload_csv(
        &pool,
        user_id,
        make_mutualfund_csv().as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("mutualfund upload_csv failed");
    assert_eq!(mutualfund_uploaded.inserted, 1);
    assert_eq!(mutualfund_uploaded.skipped, 0);
    assert_eq!(
        mutualfund_uploaded.errors,
        [] as [shared::csv_import::CsvRowError; 0]
    );

    assert_eq!(
        domain_search::<mutualfund_svc::MutualfundDomain>(
            &pool,
            user_id,
            default_mutualfund_search_params(),
        )
        .await
        .expect("mutualfund list failed")
        .data
        .len(),
        3
    );
    assert_eq!(
        bulk::delete_all::<mutualfund_svc::MutualfundDomain>(&pool, user_id)
            .await
            .expect("mutualfund delete_all failed"),
        3
    );
    assert_eq!(
        domain_search::<mutualfund_svc::MutualfundDomain>(
            &pool,
            user_id,
            default_mutualfund_search_params(),
        )
        .await
        .expect("mutualfund list after delete failed")
        .data,
        [] as [shared::domain::Mutualfund; 0]
    );

    assert_eq!(
        domain_search::<dividend_svc::DividendDomain>(
            &pool,
            user_id,
            default_dividend_search_params()
        )
        .await
        .expect("initial dividend list failed")
        .data,
        [] as [shared::domain::Dividend; 0]
    );
    let dividend_empty = dividend_svc::bulk_create(&pool, user_id, &[], RowLimit::new(i64::MAX))
        .await
        .expect("empty dividend bulk_create failed");
    assert_eq!(dividend_empty.inserted, 0);
    assert_eq!(dividend_empty.skipped, 0);

    let dividend_items = vec![make_dividend_item("9931"), make_dividend_item("9932")];
    let dividend_created =
        dividend_svc::bulk_create(&pool, user_id, &dividend_items, RowLimit::new(i64::MAX))
            .await
            .expect("dividend bulk_create failed");
    assert_eq!(dividend_created.inserted, 2);
    assert_eq!(dividend_created.skipped, 0);

    let dividend_uploaded = dividend_svc::DividendDomain::upload_csv(
        &pool,
        user_id,
        make_dividend_csv().as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("dividend upload_csv failed");
    assert_eq!(dividend_uploaded.inserted, 1);
    assert_eq!(dividend_uploaded.skipped, 0);
    assert_eq!(
        dividend_uploaded.errors,
        [] as [shared::csv_import::CsvRowError; 0]
    );

    assert_eq!(
        domain_search::<dividend_svc::DividendDomain>(
            &pool,
            user_id,
            default_dividend_search_params()
        )
        .await
        .expect("dividend list failed")
        .data
        .len(),
        3
    );
    assert_eq!(
        bulk::delete_all::<dividend_svc::DividendDomain>(&pool, user_id)
            .await
            .expect("dividend delete_all failed"),
        3
    );
    assert_eq!(
        domain_search::<dividend_svc::DividendDomain>(
            &pool,
            user_id,
            default_dividend_search_params()
        )
        .await
        .expect("dividend list after delete failed")
        .data,
        [] as [shared::domain::Dividend; 0]
    );

    assert_eq!(
        domain_search::<domestic_stock_svc::DomesticStockDomain>(
            &pool,
            user_id,
            default_domestic_stock_search_params(),
        )
        .await
        .expect("initial domestic_stock list failed")
        .data,
        [] as [shared::domain::DomesticStock; 0]
    );
    let domestic_stock_empty =
        domestic_stock_svc::bulk_create(&pool, user_id, &[], RowLimit::new(i64::MAX))
            .await
            .expect("empty domestic_stock bulk_create failed");
    assert_eq!(domestic_stock_empty.inserted, 0);
    assert_eq!(domestic_stock_empty.skipped, 0);

    let domestic_stock_items = vec![
        make_domestic_stock_item("9935"),
        make_domestic_stock_item("9936"),
    ];
    let domestic_stock_created = domestic_stock_svc::bulk_create(
        &pool,
        user_id,
        &domestic_stock_items,
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("domestic_stock bulk_create failed");
    assert_eq!(domestic_stock_created.inserted, 2);
    assert_eq!(domestic_stock_created.skipped, 0);

    let domestic_stock_uploaded = domestic_stock_svc::DomesticStockDomain::upload_csv(
        &pool,
        user_id,
        make_domestic_stock_csv().as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("domestic_stock upload_csv failed");
    assert_eq!(domestic_stock_uploaded.inserted, 1);
    assert_eq!(domestic_stock_uploaded.skipped, 0);
    assert_eq!(
        domestic_stock_uploaded.errors,
        [] as [shared::csv_import::CsvRowError; 0]
    );

    assert_eq!(
        domain_search::<domestic_stock_svc::DomesticStockDomain>(
            &pool,
            user_id,
            default_domestic_stock_search_params(),
        )
        .await
        .expect("domestic_stock list failed")
        .data
        .len(),
        3
    );
    assert_eq!(
        bulk::delete_all::<domestic_stock_svc::DomesticStockDomain>(&pool, user_id)
            .await
            .expect("domestic_stock delete_all failed"),
        3
    );
    assert_eq!(
        domain_search::<domestic_stock_svc::DomesticStockDomain>(
            &pool,
            user_id,
            default_domestic_stock_search_params(),
        )
        .await
        .expect("domestic_stock list after delete failed")
        .data,
        [] as [shared::domain::DomesticStock; 0]
    );

    assert_eq!(
        domain_search::<asset_balance_svc::AssetBalanceDomain>(
            &pool,
            user_id,
            default_asset_balance_search_params(),
        )
        .await
        .expect("initial asset_balance list failed")
        .data,
        [] as [shared::domain::AssetBalance; 0]
    );
    let asset_balance_empty =
        asset_balance_svc::bulk_create(&pool, user_id, &[], RowLimit::new(i64::MAX))
            .await
            .expect("empty asset_balance bulk_create failed");
    assert_eq!(asset_balance_empty.inserted, 0);
    assert_eq!(asset_balance_empty.skipped, 0);

    let asset_balance_items = vec![make_asset_item("9931"), make_asset_item("9901")];
    let asset_balance_created = asset_balance_svc::bulk_create(
        &pool,
        user_id,
        &asset_balance_items,
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("asset_balance bulk_create failed");
    assert_eq!(asset_balance_created.inserted, 2);
    assert_eq!(asset_balance_created.skipped, 0);
    assert_eq!(
        domain_search::<asset_balance_svc::AssetBalanceDomain>(
            &pool,
            user_id,
            default_asset_balance_search_params(),
        )
        .await
        .expect("asset_balance list after bulk_create failed")
        .data
        .len(),
        2
    );

    let asset_balance_uploaded = asset_balance_svc::AssetBalanceDomain::upload_csv(
        &pool,
        user_id,
        make_asset_balance_csv().as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("asset_balance upload_csv failed");
    assert_eq!(asset_balance_uploaded.inserted, 1);
    assert_eq!(asset_balance_uploaded.skipped, 0);
    assert_eq!(
        asset_balance_uploaded.errors,
        [] as [shared::csv_import::CsvRowError; 0]
    );

    let asset_balance_rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("asset_balance list failed")
    .data;
    assert_eq!(asset_balance_rows.len(), 1);
    assert_eq!(asset_balance_rows[0].security_code.as_str(), "9904");

    assert_eq!(
        bulk::delete_all::<asset_balance_svc::AssetBalanceDomain>(&pool, user_id)
            .await
            .expect("asset_balance delete_all failed"),
        1
    );
    assert_eq!(
        domain_search::<asset_balance_svc::AssetBalanceDomain>(
            &pool,
            user_id,
            default_asset_balance_search_params(),
        )
        .await
        .expect("asset_balance list after delete failed")
        .data,
        [] as [shared::domain::AssetBalance; 0]
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_bulk_create_replaces_previous_snapshot() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 1回目: 2銘柄を登録
    let items_a = vec![make_asset_item("9931"), make_asset_item("9932")];
    asset_balance_svc::bulk_create(&pool, user_id, &items_a, RowLimit::new(i64::MAX))
        .await
        .expect("1回目 bulk_create 失敗");

    // 2回目: 3銘柄を登録（スナップショット置き換えなので合計3件になるはず）
    let items_b = vec![
        make_asset_item("9941"),
        make_asset_item("9942"),
        make_asset_item("9943"),
    ];
    asset_balance_svc::bulk_create(&pool, user_id, &items_b, RowLimit::new(i64::MAX))
        .await
        .expect("2回目 bulk_create 失敗");

    let rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("list 失敗")
    .data;
    assert_eq!(
        rows.len(),
        3,
        "2回目のスナップショットが3件のはずが{}件",
        rows.len()
    );
    let codes: Vec<&str> = rows.iter().map(|r| r.security_code.as_str()).collect();
    assert!(codes.contains(&"9941"), "9941 が存在しない");
    assert!(codes.contains(&"9942"), "9942 が存在しない");
    assert!(codes.contains(&"9943"), "9943 が存在しない");
    assert!(!codes.contains(&"9931"), "9931 が残存している（削除漏れ）");
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_same_code_in_different_accounts() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let mut tokutei = make_asset_item("9904");
    tokutei.account = "特定".parse().unwrap();
    let mut nisa = make_asset_item("9904");
    nisa.account = "NISA".parse().unwrap();
    let mut general = make_asset_item("9904");
    general.account = "一般".parse().unwrap();
    let items = vec![tokutei, nisa, general];
    asset_balance_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("口座別の同一銘柄は別行で登録できる");

    let rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("list 失敗")
    .data;
    let accounts: Vec<Option<String>> = rows
        .iter()
        .filter(|row| row.security_code.as_str() == "9904")
        .map(|row| row.account.as_ref().map(|a| a.as_str().to_string()))
        .collect();
    let accounts: Vec<Option<&str>> = accounts.iter().map(|a| a.as_deref()).collect();
    assert_eq!(accounts.len(), 3, "口座別の行が揃っていない: {accounts:?}");
    for expected in [Some("特定"), Some("NISA"), Some("一般")] {
        assert!(accounts.contains(&expected), "{expected:?} がない");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_bulk_create_concurrent_same_user_no_mix() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let items_a = vec![make_asset_item("A001"), make_asset_item("A002")];
    let items_b = vec![
        make_asset_item("B001"),
        make_asset_item("B002"),
        make_asset_item("B003"),
    ];

    let pool_a = pool.clone();
    let pool_b = pool.clone();

    // 2タスクを同時に起動して advisory lock による直列化を確認
    let (res_a, res_b) = tokio::join!(
        tokio::spawn(async move {
            asset_balance_svc::bulk_create(&pool_a, user_id, &items_a, RowLimit::new(i64::MAX))
                .await
        }),
        tokio::spawn(async move {
            asset_balance_svc::bulk_create(&pool_b, user_id, &items_b, RowLimit::new(i64::MAX))
                .await
        }),
    );
    res_a.unwrap().expect("task_a 失敗");
    res_b.unwrap().expect("task_b 失敗");

    let rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("list 失敗")
    .data;

    // advisory lock で直列化されるため、A(2件) か B(3件) のいずれかのみ存在する
    assert!(
        rows.len() == 2 || rows.len() == 3,
        "AとBのデータが混在している可能性（{}件）",
        rows.len()
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_bulk_create_and_list() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let items = vec![
        make_dividend_item("9931"),
        make_dividend_item("9932"),
        make_dividend_item("9933"),
    ];
    let created = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("dividend bulk_create failed");
    assert_eq!(created.inserted, 3);
    assert_eq!(created.skipped, 0);

    let rows = domain_search::<dividend_svc::DividendDomain>(
        &pool,
        user_id,
        default_dividend_search_params(),
    )
    .await
    .expect("dividend list failed")
    .data;
    assert_eq!(rows.len(), 3);

    let first_page = domain_search::<dividend_svc::DividendDomain>(
        &pool,
        user_id,
        dividend_search_params_with_pagination(PaginationParams {
            page: Some(1),
            per_page: Some(2),
        }),
    )
    .await
    .expect("dividend first page list failed");
    assert_eq!(first_page.total, 3);
    assert_eq!(first_page.page, 1);
    assert_eq!(first_page.per_page, 2);
    assert_eq!(first_page.data.len(), 2);
    assert!(first_page.summary.is_none());
    assert!(first_page.facets.is_none());

    let second_page = domain_search::<dividend_svc::DividendDomain>(
        &pool,
        user_id,
        dividend_search_params_with_pagination(PaginationParams {
            page: Some(2),
            per_page: Some(2),
        }),
    )
    .await
    .expect("dividend second page list failed");
    assert_eq!(second_page.total, 3);
    assert_eq!(second_page.page, 2);
    assert_eq!(second_page.per_page, 2);
    assert_eq!(second_page.data.len(), 1);
    assert!(second_page.summary.is_none());
    assert!(second_page.facets.is_none());

    let clamped_page = domain_search::<dividend_svc::DividendDomain>(
        &pool,
        user_id,
        dividend_search_params_with_pagination(PaginationParams {
            page: Some(1),
            per_page: Some(5000),
        }),
    )
    .await
    .expect("dividend clamped page list failed");
    assert_eq!(clamped_page.total, 3);
    assert_eq!(clamped_page.per_page, 1000);

    let deleted = bulk::delete_all::<dividend_svc::DividendDomain>(&pool, user_id)
        .await
        .expect("dividend delete_all failed");
    assert_eq!(deleted, 3);

    let rows = domain_search::<dividend_svc::DividendDomain>(
        &pool,
        user_id,
        default_dividend_search_params(),
    )
    .await
    .expect("dividend list after delete failed")
    .data;
    assert_eq!(rows.len(), 0);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_bulk_create_skips_duplicates() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let items = vec![make_dividend_item("9934")];

    let first = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("first dividend bulk_create failed");
    assert_eq!(first.inserted, 1);
    assert_eq!(first.skipped, 0);

    let second = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("second dividend bulk_create failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 1);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_bulk_create_keeps_duplicate_rows_in_same_batch() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    // 同じ内容の行が CSV に2行あると2行とも入る(occurrence_index で区別)
    let items = vec![make_dividend_item("9934"), make_dividend_item("9934")];

    let first = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("duplicate dividend bulk_create failed");
    assert_eq!(first.inserted, 2);
    assert_eq!(first.skipped, 0);

    // 同じ2行の再取込では増えない
    let second = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("duplicate dividend re-upload failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 2);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn delete_transactions_only_removes_the_requested_kind() {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use backend::services::domain::search;
    use tower::ServiceExt;

    let (pool, _node) = common::start_test_pool().await;
    let stocks = [
        common::make_domestic_stock_item("9935"),
        common::make_domestic_stock_item("9936"),
        common::make_domestic_stock_item("9937"),
    ];
    let funds = [
        common::make_mutualfund_item("テスト投信A"),
        common::make_mutualfund_item("テスト投信B"),
    ];
    let limit = RowLimit::new(i64::MAX);
    for (path, remaining) in [
        ("/api/v1/domestic-stock-transactions", (0, 2)),
        ("/api/v1/mutual-fund-transactions", (3, 0)),
    ] {
        let (app, user_id, token) = common::csv_test_app(&pool).await;
        let stock = domestic_stock_svc::bulk_create(&pool, user_id, &stocks, limit)
            .await
            .unwrap();
        let fund = mutualfund_svc::bulk_create(&pool, user_id, &funds, limit)
            .await
            .unwrap();
        assert_eq!((stock.inserted, stock.skipped), (3, 0));
        assert_eq!((fund.inserted, fund.skipped), (2, 0));

        let counts = async || {
            let stocks = search::search::<domestic_stock_svc::DomesticStockDomain>(
                &pool,
                user_id,
                common::default_domestic_stock_search_params(),
            )
            .await
            .unwrap();
            let funds = search::search::<mutualfund_svc::MutualfundDomain>(
                &pool,
                user_id,
                common::default_mutualfund_search_params(),
            )
            .await
            .unwrap();
            (stocks.data.len(), funds.data.len())
        };
        assert_eq!(counts().await, (3, 2));
        let request = Request::delete(path)
            .header("cookie", format!("__Host-session_token={token}"))
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(counts().await, remaining, "{path}");
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn domestic_stock_bulk_create_skips_duplicates() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let items = vec![make_domestic_stock_item("9938")];

    let first = domestic_stock_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("first domestic_stock bulk_create failed");
    assert_eq!(first.inserted, 1);
    assert_eq!(first.skipped, 0);

    let second = domestic_stock_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("second domestic_stock bulk_create failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 1);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn mutualfund_bulk_create_skips_duplicates() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let items = vec![make_mutualfund_item("テスト投信C")];

    let first = mutualfund_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("first mutualfund bulk_create failed");
    assert_eq!(first.inserted, 1);
    assert_eq!(first.skipped, 0);

    let second = mutualfund_svc::bulk_create(&pool, user_id, &items, RowLimit::new(1))
        .await
        .expect("second mutualfund bulk_create failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 1);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn mutualfund_bulk_create_keeps_duplicate_rows_in_same_batch() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    // 同じ内容の行が CSV に2行あると2行とも入る(occurrence_index で区別)
    let items = vec![
        make_mutualfund_item("テスト投信C"),
        make_mutualfund_item("テスト投信C"),
    ];

    let first = mutualfund_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("duplicate mutualfund bulk_create failed");
    assert_eq!(first.inserted, 2);
    assert_eq!(first.skipped, 0);

    // 同じ2行の再取込では増えない
    let second = mutualfund_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("duplicate mutualfund re-upload failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 2);
}

/// 0116・0117 の backfill(md5 式)と取り込み(bulk_create 側の md5 式)が一致すること。
/// 0115 相当に戻して旧い経路で端の値の行を入れ、migration を当て直して backfill し、
/// 同じ行を bulk_create で取り込むと 0 件挿入になる(式が1文字でも違うと別物と見なされ二重に入る)
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
#[expect(
    clippy::too_many_lines,
    reason = "一続きの確認を1つのテストで順に読めるようにする"
)]
async fn dividends_mutualfunds_backfill_hash_matches_bulk_create() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 0116・0117 を取り消して旧い形に戻す(旧一意キーも戻す)
    pool.batch_execute(
        "DROP INDEX IF EXISTS public.idx_dividends_hash_occurrence; \
         DROP INDEX IF EXISTS public.idx_mutualfunds_hash_occurrence; \
         ALTER TABLE public.dividends DROP COLUMN IF EXISTS content_hash, DROP COLUMN IF EXISTS occurrence_index; \
         ALTER TABLE public.mutualfunds DROP COLUMN IF EXISTS content_hash, DROP COLUMN IF EXISTS occurrence_index;",
    )
    .await
    .expect("0116・0117 の取り消しに失敗");
    pool.batch_execute(
        "CREATE UNIQUE INDEX idx_dividends_unique ON public.dividends USING btree (user_id, settlement_date, security_code, security_name, shares, dividends_before_tax, product, account); \
         CREATE UNIQUE INDEX idx_mutualfunds_unique ON public.mutualfunds USING btree (user_id, trade_date, fund_name, shares, cancellation_amount_yen, account);",
    )
    .await
    .expect("旧一意キーの復元に失敗");
    db::query(
        "DELETE FROM _sqlx_migrations WHERE version IN (116, 117)",
        vec![],
    )
    .execute(&pool)
    .await
    .expect("migration 記録の取り消しに失敗");

    // 旧い経路で端の値の行を入れる(小数・0円・NULL・全角名)
    let div_items = vec![
        CreateDividendRequest {
            settlement_date: Date::from_calendar_date(2024, time::Month::March, 25).unwrap(),
            product: "国内株式".to_string(),
            account: "特定".parse().unwrap(),
            security_code: "9934".to_string(),
            security_name: "銘柄_9934".to_string(),
            unit_price: dec!(12.5),
            shares: dec!(100.0),
            dividends_before_tax: dec!(1000.0),
            taxes: dec!(0),
            net_amount_received: dec!(1000.0),
        },
        CreateDividendRequest {
            settlement_date: Date::from_calendar_date(2024, time::Month::June, 10).unwrap(),
            product: "投資信託".to_string(),
            account: "NISA".parse().unwrap(),
            security_code: String::new(),
            security_name: "ＡＢＣ　投信".to_string(),
            unit_price: dec!(1),
            shares: dec!(0.5),
            dividends_before_tax: dec!(2500.75),
            taxes: dec!(508.25),
            net_amount_received: dec!(1992.5),
        },
    ];
    for item in &div_items {
        let row = db::query(
            "INSERT INTO dividends (user_id, settlement_date, product, account, security_code, \
             security_name, unit_price, shares, dividends_before_tax, taxes, net_amount_received) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             ON CONFLICT (user_id, settlement_date, security_code, security_name, shares, dividends_before_tax, product, account) \
             DO NOTHING RETURNING 1",
            vec![
                Bind::from(user_id),
                Bind::from(item.settlement_date),
                Bind::from(item.product.as_str()),
                Bind::from(item.account.as_str()),
                Bind::from(item.security_code.as_str()),
                Bind::from(item.security_name.as_str()),
                Bind::from(item.unit_price),
                Bind::from(item.shares),
                Bind::from(item.dividends_before_tax),
                Bind::from(item.taxes),
                Bind::from(item.net_amount_received),
            ],
        )
        .fetch_optional::<(i32,), _>(&pool)
        .await
        .expect("旧い経路の配当挿入に失敗");
        assert!(row.is_some(), "旧い経路で配当が入るはず");
    }
    let mf_items = vec![
        CreateMutualfundRequest {
            trade_date: Date::from_calendar_date(2024, time::Month::March, 20).unwrap(),
            settlement_date: Date::from_calendar_date(2024, time::Month::March, 25).unwrap(),
            fund_name: "ＭＵＦＧ　日本株オープン".to_string(),
            dividends: None,
            account: "特定".parse().unwrap(),
            shares: dec!(1000.0),
            exchange_rate: dec!(1),
            cancellation_unit_price_yen: dec!(12000.0),
            cancellation_amount_yen: dec!(12000000.0),
            average_acquisition_price_yen: dec!(10000.0),
            realized_profit_and_loss: dec!(2000000.0),
            taxes: dec!(0),
            realized_profit_and_loss_after_tax: dec!(2000000.0),
        },
        CreateMutualfundRequest {
            trade_date: Date::from_calendar_date(2024, time::Month::May, 1).unwrap(),
            settlement_date: Date::from_calendar_date(2024, time::Month::May, 8).unwrap(),
            fund_name: "架空投信D".to_string(),
            dividends: Some("再投資型".to_string()),
            account: "NISA".parse().unwrap(),
            shares: dec!(1500.5),
            exchange_rate: dec!(150.25),
            cancellation_unit_price_yen: dec!(12500.5),
            cancellation_amount_yen: dec!(18750750.25),
            average_acquisition_price_yen: dec!(10000.0),
            realized_profit_and_loss: dec!(600000.0),
            taxes: dec!(121818.0),
            realized_profit_and_loss_after_tax: dec!(478182.0),
        },
    ];
    for item in &mf_items {
        let row = db::query(
            "INSERT INTO mutualfunds (user_id, trade_date, settlement_date, fund_name, dividends, \
             account, shares, exchange_rate, cancellation_unit_price_yen, cancellation_amount_yen, \
             average_acquisition_price_yen, realized_profit_and_loss, taxes, realized_profit_and_loss_after_tax) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
             ON CONFLICT (user_id, trade_date, fund_name, shares, cancellation_amount_yen, account) \
             DO NOTHING RETURNING 1",
            vec![
                Bind::from(user_id),
                Bind::from(item.trade_date),
                Bind::from(item.settlement_date),
                Bind::from(item.fund_name.as_str()),
                Bind::from(item.dividends.clone()),
                Bind::from(item.account.as_str()),
                Bind::from(item.shares),
                Bind::from(item.exchange_rate),
                Bind::from(item.cancellation_unit_price_yen),
                Bind::from(item.cancellation_amount_yen),
                Bind::from(item.average_acquisition_price_yen),
                Bind::from(item.realized_profit_and_loss),
                Bind::from(item.taxes),
                Bind::from(item.realized_profit_and_loss_after_tax),
            ],
        )
        .fetch_optional::<(i32,), _>(&pool)
        .await
        .expect("旧い経路の投信挿入に失敗");
        assert!(row.is_some(), "旧い経路で投信が入るはず");
    }

    // migration を当て直して backfill する
    run_migrations(&pool).await.expect("migrations failed");

    // backfill の中身を確認する
    let backfilled = db::query(
        "SELECT occurrence_index FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_all::<(i32,), _>(&pool)
    .await
    .expect("backfill の確認に失敗");
    assert_eq!(backfilled.len(), 2);
    assert!(
        backfilled.iter().all(|(index,)| *index == 0),
        "既存行は occurrence_index=0: {backfilled:?}"
    );
    let null_hash: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1 AND content_hash IS NULL",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .expect("backfill の NULL 確認に失敗");
    assert_eq!(null_hash, 0, "backfill で content_hash が埋まるはず");

    // 同じ行を bulk_create で取り込むと 0 件挿入になる
    let div_res = dividend_svc::bulk_create(&pool, user_id, &div_items, RowLimit::new(i64::MAX))
        .await
        .expect("dividend re-upload failed");
    assert_eq!(
        (div_res.inserted, div_res.skipped),
        (0, 2),
        "backfill と式が一致すれば再取込は増えない"
    );
    let mf_res = mutualfund_svc::bulk_create(&pool, user_id, &mf_items, RowLimit::new(i64::MAX))
        .await
        .expect("mutualfund re-upload failed");
    assert_eq!(
        (mf_res.inserted, mf_res.skipped),
        (0, 2),
        "backfill と式が一致すれば再取込は増えない"
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn nullable_scalar_optional_flattens_sql_null() {
    let (pool, _node) = start_test_pool().await;
    assert_eq!(
        db::query_scalar::<i32>("SELECT NULL::integer", vec![])
            .fetch_nullable_optional(&pool)
            .await
            .expect("NULL scalar を読み取れる"),
        None
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
#[expect(
    clippy::too_many_lines,
    reason = "一続きの確認を1つのテストで順に読めるようにする"
)]
async fn search_facets_group_by_domain_fields() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let mut older = make_dividend_item("9938");
    older.security_name = "旧社名".to_string();
    older.settlement_date =
        Date::from_calendar_date(2024, time::Month::try_from(3).unwrap(), 25).unwrap();
    let mut newer = make_dividend_item("9938");
    newer.security_name = "新社名".to_string();
    newer.settlement_date =
        Date::from_calendar_date(2024, time::Month::try_from(6).unwrap(), 10).unwrap();
    let mut other = make_dividend_item("9939");
    other.product = "投資信託".to_string();
    other.account = "NISA".parse().unwrap();
    other.settlement_date =
        Date::from_calendar_date(2023, time::Month::try_from(1).unwrap(), 10).unwrap();
    dividend_svc::bulk_create(
        &pool,
        user_id,
        &[older, newer, other],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("dividend bulk_create");

    let mut dividend_params = default_dividend_search_params();
    dividend_params.search.include_facets = Some(true);
    let facets = domain_search::<dividend_svc::DividendDomain>(&pool, user_id, dividend_params)
        .await
        .expect("dividend search")
        .facets
        .expect("facets 必須");
    assert_eq!(
        facets
            .products
            .expect("products")
            .iter()
            .map(|f| (f.value.as_str(), f.count))
            .collect::<Vec<_>>(),
        vec![("国内株式", Some(2)), ("投資信託", Some(1))]
    );
    assert_eq!(
        facets
            .accounts
            .expect("accounts")
            .iter()
            .map(|f| (f.value.as_str(), f.count))
            .collect::<Vec<_>>(),
        vec![("NISA", Some(1)), ("特定", Some(2))]
    );
    let securities = facets.securities.expect("securities");
    assert_eq!(securities.len(), 2);
    assert_eq!(securities[0].value, "9938");
    assert_eq!(securities[0].label, "新社名");
    assert_eq!(securities[0].count, Some(2));
    assert_eq!(securities[1].value, "9939");
    assert_eq!(securities[1].count, Some(1));
    assert_eq!(
        facets
            .years
            .expect("years")
            .iter()
            .map(|f| (f.value.as_str(), f.count))
            .collect::<Vec<_>>(),
        vec![("2024", Some(2)), ("2023", Some(1))]
    );
    assert_eq!(
        facets
            .year_months
            .expect("year_months")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["2024-06", "2024-03", "2023-01"]
    );

    let mut ds_older = make_domestic_stock_item("9935");
    ds_older.account = "NISA".parse().unwrap();
    ds_older.trade_date =
        Date::from_calendar_date(2023, time::Month::try_from(5).unwrap(), 15).unwrap();
    let ds_newer = make_domestic_stock_item("9936");
    domestic_stock_svc::bulk_create(
        &pool,
        user_id,
        &[ds_older, ds_newer],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("domestic_stock bulk_create");

    let mut ds_params = default_domestic_stock_search_params();
    ds_params.search.include_facets = Some(true);
    let facets =
        domain_search::<domestic_stock_svc::DomesticStockDomain>(&pool, user_id, ds_params)
            .await
            .expect("domestic_stock search")
            .facets
            .expect("facets 必須");
    assert_eq!(
        facets
            .accounts
            .expect("accounts")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["NISA", "特定"]
    );
    let securities = facets.securities.expect("securities");
    assert_eq!(
        securities
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["9935", "9936"]
    );
    assert_eq!(
        facets
            .years
            .expect("years")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["2024", "2023"]
    );
    assert_eq!(
        facets
            .year_months
            .expect("year_months")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["2024-03", "2023-05"]
    );

    let mf_older = make_mutualfund_item("テスト投信A");
    let mut mf_newer = make_mutualfund_item("テスト投信B");
    mf_newer.trade_date =
        Date::from_calendar_date(2023, time::Month::try_from(8).unwrap(), 1).unwrap();
    mutualfund_svc::bulk_create(
        &pool,
        user_id,
        &[mf_older, mf_newer],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("mutualfund bulk_create");

    let mut mf_params = default_mutualfund_search_params();
    mf_params.search.include_facets = Some(true);
    let facets = domain_search::<mutualfund_svc::MutualfundDomain>(&pool, user_id, mf_params)
        .await
        .expect("mutualfund search")
        .facets
        .expect("facets 必須");
    assert!(facets.products.is_none());
    assert!(facets.securities.is_none());
    assert_eq!(
        facets
            .funds
            .expect("funds")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["テスト投信A", "テスト投信B"]
    );
    assert_eq!(
        facets
            .years
            .expect("years")
            .iter()
            .map(|f| f.value.as_str())
            .collect::<Vec<_>>(),
        vec!["2024", "2023"]
    );

    let asset_items = vec![make_asset_item("9931"), make_asset_item("9901")];
    asset_balance_svc::bulk_create(&pool, user_id, &asset_items, RowLimit::new(i64::MAX))
        .await
        .expect("asset_balance bulk_create");

    let mut ab_params = default_asset_balance_search_params();
    ab_params.search.include_facets = Some(true);
    let facets = domain_search::<asset_balance_svc::AssetBalanceDomain>(&pool, user_id, ab_params)
        .await
        .expect("asset_balance search")
        .facets
        .expect("facets 必須");
    let securities = facets.securities.expect("securities");
    assert_eq!(
        securities
            .iter()
            .map(|f| (f.value.as_str(), f.count))
            .collect::<Vec<_>>(),
        vec![("9901", Some(1)), ("9931", Some(1))]
    );
    assert!(facets.products.is_none());
    assert!(facets.accounts.is_none());
    assert!(facets.funds.is_none());
    assert!(facets.years.is_none());
    assert!(facets.year_months.is_none());
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn user_row_limit_rejects_over_limit_inserts() {
    use backend::services::asset_balance::AssetBalanceDomain;
    use backend::services::dividend::DividendDomain;
    use backend::services::domain::bulk::ensure_user_row_limit_with;
    use backend::services::domestic_stock::DomesticStockDomain;
    use backend::services::mutualfund::MutualfundDomain;
    const LIMIT: RowLimit = RowLimit::new(3);

    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 追記型(dividends): 既存行数 + 追加分が上限を超えると拒否
    let items = vec![make_dividend_item("9931"), make_dividend_item("9932")];
    dividend_svc::bulk_create(&pool, user_id, &items, LIMIT)
        .await
        .expect("初回 bulk_create は成功");

    // 上限ちょうど(既存2+追加1=3)は許可、超過(既存2+追加2=4)は拒否
    assert!(
        ensure_user_row_limit_with::<DividendDomain, _>(&pool, user_id, 1, LIMIT)
            .await
            .is_ok()
    );
    let err = ensure_user_row_limit_with::<DividendDomain, _>(&pool, user_id, 2, LIMIT)
        .await
        .expect_err("既存2+追加2=4 > 3 で拒否");
    assert!(
        matches!(err, backend::errors::ApiError::Validation(_)),
        "期待しないエラー: {err:?}"
    );

    let domestic_items = vec![
        make_domestic_stock_item("9940"),
        make_domestic_stock_item("9914"),
    ];
    domestic_stock_svc::bulk_create(&pool, user_id, &domestic_items, LIMIT)
        .await
        .expect("初回 bulk_create は成功");
    assert!(
        ensure_user_row_limit_with::<DomesticStockDomain, _>(&pool, user_id, 1, LIMIT)
            .await
            .is_ok()
    );
    let err = ensure_user_row_limit_with::<DomesticStockDomain, _>(&pool, user_id, 2, LIMIT)
        .await
        .expect_err("既存2+追加2=4 > 3 で拒否");
    assert!(
        matches!(err, backend::errors::ApiError::Validation(_)),
        "期待しないエラー: {err:?}"
    );

    let mutualfund_items = vec![
        make_mutualfund_item("ファンドA"),
        make_mutualfund_item("ファンドB"),
    ];
    mutualfund_svc::bulk_create(&pool, user_id, &mutualfund_items, LIMIT)
        .await
        .expect("初回 bulk_create は成功");
    assert!(
        ensure_user_row_limit_with::<MutualfundDomain, _>(&pool, user_id, 1, LIMIT)
            .await
            .is_ok()
    );
    let err = ensure_user_row_limit_with::<MutualfundDomain, _>(&pool, user_id, 2, LIMIT)
        .await
        .expect_err("既存2+追加2=4 > 3 で拒否");
    assert!(
        matches!(err, backend::errors::ApiError::Validation(_)),
        "期待しないエラー: {err:?}"
    );

    // 置換型(asset_balances): 追加分のみで上限判定(既存行数を見ない)
    let asset_items = vec![make_asset_item("9931"), make_asset_item("9901")];
    asset_balance_svc::bulk_create(&pool, user_id, &asset_items, LIMIT)
        .await
        .expect("asset_balances は置換のため上限内");
    // 既存2件あっても追加分4件 > 上限3 で拒否(既存行数を見ない)
    let err = ensure_user_row_limit_with::<AssetBalanceDomain, _>(&pool, user_id, 4, LIMIT)
        .await
        .expect_err("追加4件 > 上限3 で拒否");
    assert!(
        matches!(err, backend::errors::ApiError::Validation(_)),
        "期待しないエラー: {err:?}"
    );
    assert!(
        ensure_user_row_limit_with::<AssetBalanceDomain, _>(&pool, user_id, 3, LIMIT)
            .await
            .is_ok()
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn bulk_create_respects_user_row_limit() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let items = vec![make_dividend_item("9931")];

    // 上限値は引数で渡す(プロセス全体の環境変数を書き換えると並行テストに影響する)
    let err = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(0))
        .await
        .expect_err("上限0で追加1件でも拒否");
    assert!(
        matches!(err, backend::errors::ApiError::Validation(_)),
        "期待しないエラー: {err:?}"
    );
    dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(100))
        .await
        .expect("上限内なら成功");
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn user_row_limit_counts_only_new_dividends() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let other = create_test_user(&pool).await;
    let limit = RowLimit::new(2);
    let mut items = vec![make_dividend_item("9931"), make_dividend_item("9932")];
    items[1].net_amount_received = dec!(1594);
    let amounts = async |id| {
        db::query(
            "SELECT security_code, net_amount_received::bigint FROM dividends WHERE user_id = $1 ORDER BY security_code",
            vec![Bind::from(id)],
        )
        .fetch_all::<(String, i64), _>(&pool)
        .await
        .unwrap()
    };

    let all = dividend_svc::bulk_create(&pool, other, &items, limit)
        .await
        .unwrap();
    assert_eq!((all.inserted, all.skipped), (2, 0));
    let expected = amounts(other).await;
    assert_eq!(expected, [("9931".into(), 797), ("9932".into(), 1594)]);

    dividend_svc::bulk_create(&pool, user_id, &items[..1], limit)
        .await
        .unwrap();
    for counts in [(1, 1), (0, 2)] {
        let result = dividend_svc::bulk_create(&pool, user_id, &items, limit)
            .await
            .unwrap();
        assert_eq!((result.inserted, result.skipped), counts);
        assert_eq!(amounts(user_id).await, expected);
    }
    items.push(make_dividend_item("9933"));
    let result = dividend_svc::bulk_create(&pool, user_id, &items, limit).await;
    assert!(matches!(
        result,
        Err(backend::errors::ApiError::Validation(_))
    ));
    assert_eq!(amounts(user_id).await, expected);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn concurrent_dividend_imports_share_the_user_row_limit() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let limit = RowLimit::new(1);
    let a = [make_dividend_item("9931")];
    let b = [make_dividend_item("9932")];
    let results = tokio::join!(
        dividend_svc::bulk_create(&pool, user_id, &a, limit),
        dividend_svc::bulk_create(&pool, user_id, &b, limit),
    );
    assert!(matches!(
        results,
        (Ok(_), Err(backend::errors::ApiError::Validation(_)))
            | (Err(backend::errors::ApiError::Validation(_)), Ok(_))
    ));
    let count = db::query_scalar::<i64>(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
}

///  `|` を含む異なる配当明細を別の取込として保存する。
/// 旧式 `md5(a || '|' || b ...)` では両組が同じ連結文字列になり、
/// 先に保存した行のハッシュ件数によって後の明細がスキップされ得た。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_bulk_create_distinguishes_delimiter_collision() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let mut first = make_dividend_item("1234|A");
    first.security_name = "B".to_string();
    let mut second = make_dividend_item("1234");
    second.security_name = "A|B".to_string();

    let created = dividend_svc::bulk_create(
        &pool,
        user_id,
        &[first.clone(), second.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("delimiter collision rows failed");
    assert_eq!(
        (created.inserted, created.skipped),
        (2, 0),
        "区切り文字を含む別明細は2行とも保存する"
    );

    // 同一CSVの再取込では増えない
    let retried =
        dividend_svc::bulk_create(&pool, user_id, &[first, second], RowLimit::new(i64::MAX))
            .await
            .expect("delimiter collision re-upload failed");
    assert_eq!(
        (retried.inserted, retried.skipped),
        (0, 2),
        "同一CSVの再取込で件数は増えない"
    );
}

///  投信でも `|` を含む異なる明細を区別する (fund_name と dividends の境界)。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn mutualfund_bulk_create_distinguishes_delimiter_collision() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let mut first = make_mutualfund_item("X|A");
    first.dividends = Some("B".to_string());
    let mut second = make_mutualfund_item("X");
    second.dividends = Some("A|B".to_string());

    let created = mutualfund_svc::bulk_create(
        &pool,
        user_id,
        &[first.clone(), second.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("delimiter collision rows failed");
    assert_eq!(
        (created.inserted, created.skipped),
        (2, 0),
        "区切り文字を含む別明細は2行とも保存する"
    );

    let retried =
        mutualfund_svc::bulk_create(&pool, user_id, &[first, second], RowLimit::new(i64::MAX))
            .await
            .expect("delimiter collision re-upload failed");
    assert_eq!(
        (retried.inserted, retried.skipped),
        (0, 2),
        "同一CSVの再取込で件数は増えない"
    );
}

///  国内株式でも `|` を含む異なる明細を区別する。
/// 銘柄コードは検証で `|` を許さないため `from_raw` でハッシュ層を直接検証する。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn domestic_stock_bulk_create_distinguishes_delimiter_collision() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let mut first = make_domestic_stock_item("9901");
    first.security_code = SecurityCode::from_raw("1234|A".to_string());
    first.security_name = "B".to_string();
    let mut second = make_domestic_stock_item("9901");
    second.security_code = SecurityCode::from_raw("1234".to_string());
    second.security_name = "A|B".to_string();

    let created = domestic_stock_svc::bulk_create(
        &pool,
        user_id,
        &[first.clone(), second.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("delimiter collision rows failed");
    assert_eq!(
        (created.inserted, created.skipped),
        (2, 0),
        "区切り文字を含む別明細は2行とも保存する"
    );

    let retried =
        domestic_stock_svc::bulk_create(&pool, user_id, &[first, second], RowLimit::new(i64::MAX))
            .await
            .expect("delimiter collision re-upload failed");
    assert_eq!(
        (retried.inserted, retried.skipped),
        (0, 2),
        "同一CSVの再取込で件数は増えない"
    );
}

///  数値表記の差 (`100` と `100.0`) の扱いを検証する。
/// `numeric::text` はスケールを保持するため別ハッシュになり、別行として登録される。
/// 保存層では正規化しない (CSV 側の正規化は util の単体テストで固定する)。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_bulk_create_numeric_notation_registers_separately() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let mut plain = make_dividend_item("9951");
    plain.unit_price = dec!(100);
    let mut scaled = make_dividend_item("9951");
    scaled.unit_price = dec!(100.0);

    let created = dividend_svc::bulk_create(
        &pool,
        user_id,
        &[plain.clone(), scaled.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("numeric notation rows failed");
    assert_eq!(
        (created.inserted, created.skipped),
        (2, 0),
        "数値表記の差は現行では別行になる"
    );

    // 同じ表記の再取込では増えない
    let retried =
        dividend_svc::bulk_create(&pool, user_id, &[plain, scaled], RowLimit::new(i64::MAX))
            .await
            .expect("numeric notation re-upload failed");
    assert_eq!(
        (retried.inserted, retried.skipped),
        (0, 2),
        "同一表記の再取込で件数は増えない"
    );
}

/// 旧Worker相当の配当取り込み。ハッシュ件数のみで数える旧式 (本PR前の `dedup_insert_sql`
/// と同一)。コード凍結中の旧Workerの振る舞いを再現し、新→旧の逆順を検証するための
/// 参照実装。戻り値は挿入行数。単一方式のため新Workerと同じハッシュ式・列順を使う。
async fn old_style_dividend_import(
    pool: &db::Db,
    user_id: shared::value::UserId,
    items: &[CreateDividendRequest],
) -> u64 {
    let user_ids = vec![user_id; items.len()];
    let settlement_dates: Vec<time::Date> = items.iter().map(|i| i.settlement_date).collect();
    let products: Vec<String> = items.iter().map(|i| i.product.clone()).collect();
    let accounts: Vec<String> = items
        .iter()
        .map(|i| i.account.as_str().to_owned())
        .collect();
    let security_codes: Vec<String> = items.iter().map(|i| i.security_code.clone()).collect();
    let security_names: Vec<String> = items.iter().map(|i| i.security_name.clone()).collect();
    let unit_prices: Vec<rust_decimal::Decimal> = items.iter().map(|i| i.unit_price).collect();
    let shares: Vec<rust_decimal::Decimal> = items.iter().map(|i| i.shares).collect();
    let before_taxes: Vec<rust_decimal::Decimal> =
        items.iter().map(|i| i.dividends_before_tax).collect();
    let taxes: Vec<rust_decimal::Decimal> = items.iter().map(|i| i.taxes).collect();
    let net_amounts: Vec<rust_decimal::Decimal> =
        items.iter().map(|i| i.net_amount_received).collect();
    db::query(
        "WITH batch_data AS (SELECT user_id, settlement_date, product, account, security_code, \
         security_name, unit_price, shares, dividends_before_tax, taxes, net_amount_received, \
         ordinality, md5(settlement_date::text || '|' || product || '|' || account || '|' || \
         security_code || '|' || security_name || '|' || unit_price::text || '|' || shares::text || '|' || \
         dividends_before_tax::text || '|' || taxes::text || '|' || net_amount_received::text) AS content_hash \
         FROM UNNEST($1::uuid[], $2::date[], $3::text[], $4::text[], $5::text[], $6::text[], \
         $7::numeric[], $8::numeric[], $9::numeric[], $10::numeric[], $11::numeric[]) \
         WITH ORDINALITY AS t(user_id, settlement_date, product, account, security_code, \
         security_name, unit_price, shares, dividends_before_tax, taxes, net_amount_received, ordinality)), \
         batch_indexed AS (SELECT *, ROW_NUMBER() OVER (PARTITION BY content_hash ORDER BY ordinality)::int4 \
         AS batch_occurrence_index FROM batch_data), \
         db_counts AS (SELECT content_hash, COUNT(*)::int4 AS existing_count FROM dividends \
         WHERE user_id = $12::uuid GROUP BY content_hash) \
         INSERT INTO dividends (user_id, settlement_date, product, account, security_code, \
         security_name, unit_price, shares, dividends_before_tax, taxes, net_amount_received, \
         content_hash, occurrence_index) \
         SELECT b.user_id, b.settlement_date, b.product, b.account, b.security_code, \
         b.security_name, b.unit_price, b.shares, b.dividends_before_tax, b.taxes, \
         b.net_amount_received, b.content_hash, b.batch_occurrence_index \
         FROM batch_indexed b LEFT JOIN db_counts d ON b.content_hash = d.content_hash \
         WHERE b.batch_occurrence_index > COALESCE(d.existing_count, 0) \
         ON CONFLICT (user_id, content_hash, occurrence_index) DO NOTHING",
        vec![
            Bind::from(user_ids),
            Bind::from(settlement_dates),
            Bind::from(products),
            Bind::from(accounts),
            Bind::from(security_codes),
            Bind::from(security_names),
            Bind::decimal_vec(unit_prices),
            Bind::decimal_vec(shares),
            Bind::decimal_vec(before_taxes),
            Bind::decimal_vec(taxes),
            Bind::decimal_vec(net_amounts),
            Bind::from(user_id),
        ],
    )
    .execute(pool)
    .await
    .expect("old style import failed")
}

/// 逆順の検証: 新Workerで書いた行を旧Worker相当が再取込しても増えない。
/// 単一方式 (旧ハッシュを索引と保存に維持) のため、新Workerの書き込みは旧Workerの
/// 数え方でも同一ハッシュに見える。逆順をテストし、新→旧の重複がないことを保証する。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_new_then_old_import_does_not_duplicate() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let item = make_dividend_item("9971");

    let created = dividend_svc::bulk_create(
        &pool,
        user_id,
        std::slice::from_ref(&item),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("new worker import failed");
    assert_eq!(
        (created.inserted, created.skipped),
        (1, 0),
        "新Workerで1件入る"
    );

    let inserted = old_style_dividend_import(&pool, user_id, &[item]).await;
    assert_eq!(inserted, 0, "旧Worker相当の再取込で増えない");
    let count: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .expect("件数の確認に失敗");
    assert_eq!(count, 1, "新→旧でも二重登録されない");
}

/// 同一明細の累積取込で採番に穴を作らない。新Workerで1件→同一2件と取り込むと
/// 未保存分だけを詰めて振り直すため occurrence_index は 1,2 と詰まる。
/// 穴があると旧Workerの件数数えとずれて再取込で欠落するため、
/// 旧Worker相当で3件取り込んで3件目だけ増えることを確かめる。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_cumulative_import_keeps_dense_numbering_for_old_worker() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let item = make_dividend_item("9971");

    let first = dividend_svc::bulk_create(
        &pool,
        user_id,
        std::slice::from_ref(&item),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("new worker import failed");
    assert_eq!((first.inserted, first.skipped), (1, 0), "1件目が入る");

    let second = dividend_svc::bulk_create(
        &pool,
        user_id,
        &[item.clone(), item.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("new worker re-import failed");
    assert_eq!(
        (second.inserted, second.skipped),
        (1, 1),
        "2件目は1件だけ増える"
    );
    let indices: Vec<i32> = db::query(
        "SELECT occurrence_index FROM dividends WHERE user_id = $1 ORDER BY occurrence_index",
        vec![Bind::from(user_id)],
    )
    .fetch_all::<(i32,), _>(&pool)
    .await
    .expect("採番の確認に失敗")
    .into_iter()
    .map(|(index,)| index)
    .collect();
    assert_eq!(indices, vec![1, 2], "採番に穴がない: {indices:?}");

    // 旧Worker相当で3件取り込むと、欠けていた3件目だけ増える(件数数えと番号が一致するため)
    let inserted =
        old_style_dividend_import(&pool, user_id, &[item.clone(), item.clone(), item]).await;
    assert_eq!(inserted, 1, "旧Worker相当で3件目だけ増える");
    let count: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .expect("件数の確認に失敗");
    assert_eq!(count, 3, "3件そろって欠落なし");
}

/// 元からの誤判定と新規の回帰の区別: 旧Worker相当は `|` 衝突する別内容Bを
/// 同一ハッシュと見なして落とす (元からの誤判定。Bは保存されない)。
/// 新Workerは内容列の突き合わせでBを区別して追加する (本PRの修正)。
/// 旧の欠落を新が回復でき、再取込では増えない。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_old_worker_collapses_pipe_collision_new_worker_recovers() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let mut content_a = make_dividend_item("1234|A");
    content_a.security_name = "B".to_string();
    let mut content_b = make_dividend_item("1234");
    content_b.security_name = "A|B".to_string();

    assert_eq!(
        old_style_dividend_import(&pool, user_id, &[content_a.clone()]).await,
        1,
        "旧Worker相当でAが入る"
    );
    assert_eq!(
        old_style_dividend_import(&pool, user_id, &[content_b.clone()]).await,
        0,
        "旧Worker相当は衝突するBを落とす (元からの誤判定)"
    );
    let count: i64 = db::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one(&pool)
    .await
    .expect("件数の確認に失敗");
    assert_eq!(count, 1, "旧Worker相当ではBが保存されない");

    let res = dividend_svc::bulk_create(
        &pool,
        user_id,
        &[content_a.clone(), content_b.clone()],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("new worker import failed");
    assert_eq!(
        (res.inserted, res.skipped),
        (1, 1),
        "新WorkerはAをスキップしBだけ追加する"
    );
    let names = db::query(
        "SELECT security_name FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_all::<(String,), _>(&pool)
    .await
    .expect("内容の確認に失敗");
    let names: Vec<&str> = names.iter().map(|(name,)| name.as_str()).collect();
    assert_eq!(names.len(), 2, "行が2件ある: {names:?}");
    assert!(names.contains(&"B"), "内容Aが残る: {names:?}");
    assert!(names.contains(&"A|B"), "内容Bが回復される: {names:?}");

    // さらに同じ [A, B] を新Workerで再取込しても増えない
    let res2 = dividend_svc::bulk_create(
        &pool,
        user_id,
        &[content_a, content_b],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("new worker re-upload failed");
    assert_eq!(
        (res2.inserted, res2.skipped),
        (0, 2),
        "回復後の再取込で増えない"
    );
}
