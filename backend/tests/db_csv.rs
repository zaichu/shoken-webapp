use axum::{body::to_bytes, http::StatusCode};
use backend::services::csv::pipeline::CsvImport;
use backend::{
    db::{self, Bind},
    models::csv_import::{CsvPreviewResponse, CsvUploadResponse},
    models::dividend::CreateDividendRequest,
    models::domestic_stock::CreateDomesticStockRequest,
    services::asset_balance as asset_balance_svc,
    services::csv::stats,
    services::dividend as dividend_svc,
    services::domain::bulk::{self, RowLimit},
    services::domain::search,
    services::domain::search::search as domain_search,
    services::domestic_stock as domestic_stock_svc,
    services::fund_balance,
    services::mutualfund as mutualfund_svc,
    services::stock_price::{self, ClosePrice},
};
use rust_decimal_macros::dec;
use shared::csv_kind_stats::{CsvKind, CsvKindStat};
use shared::value::{SecurityCode, UserId};
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

mod common;

use common::*;

/// 置換型の資産CSVは、行エラー・有効行0件のとき保存前に拒否され、
/// 既存残高と共有価格が変わらないことを確かめる(#1336)。
/// 追記型CSVの部分成功は従来通り維持する
const VALID_ROW_9931: &str = "\"9931\",\"架空水産\",\"100\",\"0\",\"100\",\"0\",\"500\",\"50000\",\"600\",\"5\",\"60000\",\"20.0\"";

const VALID_ROW_9901: &str = "\"9901\",\"架空資源開発\",\"200\",\"0\",\"200\",\"0\",\"2000\",\"400000\",\"3000\",\"50\",\"600000\",\"50.00\"";

const BAD_SHARES_ROW: &str = "\"9905\",\"架空ゲーム\",\"N/A\",\"0\",\"1,000\",\"0\",\"5,000.00\",\"5,000,000\",\"7,000.0\",\"100.0\",\"7,000,000\",\"40.00\"";

const BAD_PRICE_ROW: &str = "\"9901\",\"架空資源開発\",\"200\",\"0\",\"200\",\"0\",\"2,000.00\",\"400,000\",\"不明\",\"50.0\",\"600,000\",\"50.00\"";

const SUMMARY_ONLY_ROW: &str = ",,,,,,特定口座合計,\"5,400,000\",,,\"7,600,000\",\"40.74\"";

const FIRST_ACCOUNT: &str = concat!(
    "■特定口座\n",
    "銘柄コード,銘柄名,保有数量［株］,平均取得価額［円］,取得総額［円］,現在値［円］,時価評価額［円］\n",
    "9931,架空水産,100,500,50000,600,60000\n",
    "■一般口座\n",
);
const SWAPPED_COLUMNS: &str = concat!(
    "銘柄コード,銘柄名,平均取得価額［円］,保有数量［株］,取得総額［円］,現在値［円］,時価評価額［円］\n",
    "9901,架空資源開発,400,200,80000,450,90000",
);

#[test]
fn asset_balance_preview_reports_swapped_repeated_header() {
    let csv = format!("{FIRST_ACCOUNT}{SWAPPED_COLUMNS}");
    let preview = asset_balance_svc::AssetBalanceDomain::preview_csv(csv.as_bytes()).unwrap();
    assert_eq!(preview.errors.len(), 1);
    assert_eq!(preview.errors[0].row, 4);
    assert_eq!(preview.valid_rows, 1);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_repeated_header_mismatch_preserves_shares() {
    use backend::services::asset_balance::AssetBalanceDomain;

    let (pool, _node) = common::start_test_pool().await;
    let user_id = common::create_test_user(&pool).await;
    let valid = format!(
        "{FIRST_ACCOUNT} 銘柄コード ,銘柄名, 保有数量[株] ,平均取得価額[円],取得総額[円],現在値[円],時価評価額[円]\n\
         9901,架空資源開発,200,400,80000,450,90000"
    );
    let limit = RowLimit::new(i64::MAX);
    AssetBalanceDomain::upload_csv(&pool, user_id, valid.as_bytes(), limit)
        .await
        .unwrap();
    let before = common::asset_balance_rows(&pool, user_id).await;
    assert_eq!(
        before,
        [("9901".into(), "200".into()), ("9931".into(), "100".into())]
    );

    let swapped = format!("{FIRST_ACCOUNT}{SWAPPED_COLUMNS}");
    let result = AssetBalanceDomain::upload_csv(&pool, user_id, swapped.as_bytes(), limit).await;
    assert_eq!(common::asset_balance_rows(&pool, user_id).await, before);
    assert!(matches!(
        result,
        Err(backend::errors::ApiError::Validation(_))
    ));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn duplicate_quantity_headers_preserve_balances() {
    let (pool, _node) = start_test_pool().await;
    let (app, user_id, session) = csv_test_app(&pool).await;
    for (kind, header, row, unit, shares, sql) in [
        (
            "asset",
            "■特定口座\n銘柄コード,銘柄名,保有数量［株］,平均取得価額[円],取得総額[円],現在値[円],時価評価額[円]",
            "9931,架空水産,100,10,1000,11,1100",
            "株",
            100,
            "SELECT shares::bigint, (shares * current_price)::bigint FROM asset_balances_view WHERE user_id = $1",
        ),
        (
            "fund",
            "投資信託種別,口座区分,ファンド,保有数量［口］,平均取得価額[円],取得総額[円],基準価額[円],時価評価額[円],評価損益[円]",
            "投資信託,特定,架空積立ファンド,10000,1000,1000,1100,1100,100",
            "口",
            10000,
            "SELECT shares::bigint, market_value::bigint FROM fund_balances WHERE user_id = $1",
        ),
    ] {
        let path = format!("/api/v1/{kind}-balance-imports");
        let valid = format!("{header},,備考,,備考\n{row},,甲,,乙");
        let seed = post_csv(&app, session, &path, &valid).await;
        assert_eq!(seed.status(), StatusCode::CREATED, "{kind}");
        let balances = || db::query(sql, vec![Bind::from(user_id)]);
        let before = balances().fetch_all::<(i64, i64), _>(&pool).await.unwrap();
        assert_eq!(before, [(shares, 1100)], "{kind}");

        let duplicate = format!("{header},保有数量[{unit}]\n{row},1");
        let preview_path = format!("/api/v1/{kind}-balance-import-validations");
        let response = post_csv(&app, session, &preview_path, &duplicate).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let preview: CsvPreviewResponse = serde_json::from_slice(&body).unwrap();
        let saved = post_csv(&app, session, &path, &duplicate).await;
        let after = balances().fetch_all::<(i64, i64), _>(&pool).await.unwrap();
        assert_eq!(
            (
                preview.valid_rows,
                preview.errors.len(),
                saved.status(),
                after
            ),
            (0, 1, StatusCode::BAD_REQUEST, before),
            "{kind}"
        );
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_csv_reimport_keeps_same_day_confirmed_price() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    asset_balance_svc::bulk_create(
        &pool,
        user_id,
        &[make_asset_item("9904")],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("初回 bulk_create 失敗");

    let code: SecurityCode = "9904".parse().unwrap();
    let confirmed = ClosePrice {
        close: dec!(2700),
        as_of: Date::from_calendar_date(2026, time::Month::try_from(10).unwrap(), 14).unwrap(),
        prev_close: Some(dec!(2650)),
        split: None,
    };
    stock_price::apply_close_price(&pool, &code, &confirmed)
        .await
        .expect("確定値の適用");

    // 別価格を載せた再取込でも確定値は残り、確定値のない銘柄だけ CSV 値が入る
    let mut reimported = make_asset_item("9904");
    reimported.current_price = dec!(9999);
    reimported.daily_change = dec!(-999);
    let mut fresh = make_asset_item("9914");
    fresh.current_price = dec!(1234.5);
    asset_balance_svc::bulk_create(
        &pool,
        user_id,
        &[reimported, fresh],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("再取込");
    common::set_asset_imported_at(
        &pool,
        user_id,
        time::macros::datetime!(2026-10-14 19:00 +09),
    )
    .await;

    let rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("list 失敗")
    .data;
    assert_eq!(rows.len(), 2);
    let by_code = |code: &str| {
        rows.iter()
            .find(|r| r.security_code.as_str() == code)
            .expect("行がある")
    };
    let confirmed_row = by_code("9904");
    assert_eq!(confirmed_row.current_price, dec!(2700), "確定値は消えない");
    assert_eq!(confirmed_row.daily_change, dec!(50));
    assert_eq!(
        confirmed_row.price_as_of,
        Some(Date::from_calendar_date(2026, time::Month::try_from(10).unwrap(), 14).unwrap())
    );
    let seeded_row = by_code("9914");
    assert_eq!(seeded_row.current_price, dec!(1234.5));
    assert_eq!(seeded_row.price_as_of, None, "CSV 取込値は未確認");

    // 個人CSV価格は利用者ごとに独立し、別利用者の取込では変わらない
    let other_user = create_test_user(&pool).await;
    let mut other_import = make_asset_item("9914");
    other_import.current_price = dec!(2000);
    asset_balance_svc::bulk_create(&pool, other_user, &[other_import], RowLimit::new(i64::MAX))
        .await
        .expect("別利用者の取込");

    let rows = domain_search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user_id,
        default_asset_balance_search_params(),
    )
    .await
    .expect("list 失敗")
    .data;
    let updated_row = rows
        .iter()
        .find(|r| r.security_code.as_str() == "9914")
        .expect("行がある");
    // 個人CSV価格は利用者ごとに独立し、別利用者の取込では変わらない
    assert_eq!(updated_row.current_price, dec!(1234.5));
    assert_eq!(updated_row.price_as_of, None);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_csv_keeps_same_detail_in_different_accounts() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 同一入金日・同一銘柄・同一数量・同一額で、口座または商品だけ違う明細は別データ
    let csv = concat!(
        "入金日,商品,口座,銘柄コード,銘柄,受取通貨,単価[円/現地通貨],数量[株/口],配当・分配金合計（税引前）[円/現地通貨],税額合計[円/現地通貨],受取金額[円/現地通貨]\n",
        "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"\n",
        "\"2025/12/09\",\"国内株式\",\"NISA\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"\n",
        "\"2025/12/09\",\"投資信託\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\""
    );

    let first = dividend_svc::DividendDomain::upload_csv(
        &pool,
        user_id,
        csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("dividend upload_csv failed");
    assert_eq!(first.inserted, 3);
    assert_eq!(first.skipped, 0);
    assert_eq!(first.errors, [] as [shared::csv_import::CsvRowError; 0]);

    // 同じ CSV の再取込では増えない
    let second = dividend_svc::DividendDomain::upload_csv(
        &pool,
        user_id,
        csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("dividend re-upload_csv failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 3);
    assert_eq!(second.errors, [] as [shared::csv_import::CsvRowError; 0]);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn dividend_csv_rejects_foreign_currency_rows() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 円限定の現仕様: 外貨行は行エラーとなり、円の行だけが保存される
    let csv = concat!(
        "入金日,商品,口座,銘柄コード,銘柄,受取通貨,単価[円/現地通貨],数量[株/口],配当・分配金合計（税引前）[円/現地通貨],税額合計[円/現地通貨],受取金額[円/現地通貨]\n",
        "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"9908\",\"架空リース\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"\n",
        "\"2025/12/09\",\"外国株式\",\"特定・一般\",\"AAPL\",\"アップル\",\"米ドル\",\"200.00\",\"10\",\"1000\",\"100\",\"900\""
    );

    let uploaded = dividend_svc::DividendDomain::upload_csv(
        &pool,
        user_id,
        csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("dividend upload_csv failed");
    assert_eq!(uploaded.inserted, 1);
    assert_eq!(uploaded.errors.len(), 1);
    assert_eq!(uploaded.errors[0].row, 2);

    let mut params = default_dividend_search_params();
    params.search.include_summary = Some(true);
    let res = domain_search::<dividend_svc::DividendDomain>(&pool, user_id, params)
        .await
        .expect("dividend list failed");
    assert_eq!(res.data.len(), 1);
    assert_eq!(res.data[0].security_code, "9908");

    let summary = res.summary.expect("summary required");
    assert_eq!(summary.total_dividends_before_tax, dec!(18000));
    assert_eq!(summary.total_net_amount_received, dec!(14344));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn mutualfund_csv_keeps_same_trade_in_different_accounts() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    // 同一約定日・同一ファンド・同一数量・同一解約額で、口座だけ違う明細は別データ
    let csv = concat!(
        "約定日,受渡日,ファンド名,分配金,口座,取引,数量[口],為替レート［円］,解約単価［円］,解約額［円］,平均取得価額［円］,実現損益［円］\n",
        "\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"特定\",\"解約\",\"1000\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\"\n",
        "\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"NISA\",\"解約\",\"1000\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\""
    );

    let first = mutualfund_svc::MutualfundDomain::upload_csv(
        &pool,
        user_id,
        csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("mutualfund upload_csv failed");
    assert_eq!(first.inserted, 2);
    assert_eq!(first.skipped, 0);
    assert_eq!(first.errors, [] as [shared::csv_import::CsvRowError; 0]);

    // 同じ CSV の再取込では増えない
    let second = mutualfund_svc::MutualfundDomain::upload_csv(
        &pool,
        user_id,
        csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("mutualfund re-upload_csv failed");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, 2);
    assert_eq!(second.errors, [] as [shared::csv_import::CsvRowError; 0]);

    let mut params = common::default_mutualfund_search_params();
    params.search.include_summary = Some(true);
    let result = search::search::<mutualfund_svc::MutualfundDomain>(&pool, user_id, params)
        .await
        .unwrap();
    assert_eq!(result.data.len(), 2);
    for (account, taxes, net) in [
        ("特定", dec!(121890), dec!(478110)),
        ("NISA", dec!(0), dec!(600000)),
    ] {
        let row = result
            .data
            .iter()
            .find(|row| row.account.as_str() == account)
            .unwrap();
        assert_eq!(row.taxes, taxes, "{account}");
        assert_eq!(row.realized_profit_and_loss_after_tax, net, "{account}");
    }
    let summary = result.summary.unwrap();
    assert_eq!(summary.total_realized_profit_and_loss, dec!(1200000));
    assert_eq!(summary.total_taxes, dec!(121890));
    assert_eq!(
        summary.total_realized_profit_and_loss_after_tax,
        dec!(1078110)
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn asset_balance_csv_upload_rejects_invalid_or_empty() {
    use backend::services::asset_balance::AssetBalanceDomain;
    use backend::services::dividend::DividendDomain;

    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let seed = vec![make_asset_item("9904"), make_asset_item("9905")];
    asset_balance_svc::bulk_create(&pool, user_id, &seed, RowLimit::new(i64::MAX))
        .await
        .expect("seed bulk_create failed");

    // 正常CSVは従来通り全置換される
    let ok = AssetBalanceDomain::upload_csv(
        &pool,
        user_id,
        asset_balance_csv(&[VALID_ROW_9931, VALID_ROW_9901]).as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("正常CSVは取り込める");
    assert_eq!((ok.inserted, ok.errors.is_empty()), (2, true));
    assert_eq!(
        asset_balance_rows(&pool, user_id).await,
        vec![
            ("9901".to_string(), "200".to_string()),
            ("9931".to_string(), "100".to_string()),
        ]
    );

    // 拒否ケースの比較基準になる状態へ戻す
    asset_balance_svc::bulk_create(&pool, user_id, &seed, RowLimit::new(i64::MAX))
        .await
        .expect("re-seed bulk_create failed");
    let balances_before = asset_balance_rows(&pool, user_id).await;
    let prices_before = security_price_rows(&pool).await;

    for (label, csv) in [
        (
            "1行不正",
            asset_balance_csv(&[VALID_ROW_9931, BAD_SHARES_ROW]),
        ),
        (
            "全行不正",
            asset_balance_csv(&[BAD_SHARES_ROW, BAD_PRICE_ROW]),
        ),
        ("有効行0件", asset_balance_csv(&[SUMMARY_ONLY_ROW])),
        ("データ行なし", asset_balance_csv(&[])),
    ] {
        let err =
            AssetBalanceDomain::upload_csv(&pool, user_id, csv.as_bytes(), RowLimit::new(i64::MAX))
                .await
                .expect_err(label);
        assert!(
            matches!(err, backend::errors::ApiError::Validation(_)),
            "{label}: {err:?}"
        );
        assert_eq!(
            asset_balance_rows(&pool, user_id).await,
            balances_before,
            "{label}"
        );
        assert_eq!(security_price_rows(&pool).await, prices_before, "{label}");
    }

    // 追記型(配当)は行エラーがあっても有効行だけ取り込む従来仕様を維持する
    let dividend_csv = concat!(
        "入金日,商品,口座,銘柄コード,銘柄,受取通貨,単価[円/現地通貨],数量[株/口],配当・分配金合計（税引前）[円/現地通貨],税額合計[円/現地通貨],受取金額[円/現地通貨]\n",
        "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"8592\",\"テスト配当\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"\n",
        "\"N/A\",\"国内株式\",\"特定\",\"8593\",\"不正行\",\"円\",\"1\",\"1\",\"1\",\"1\",\"1\""
    );
    let res = DividendDomain::upload_csv(
        &pool,
        user_id,
        dividend_csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("追記型CSVは部分成功する");
    assert_eq!((res.inserted, res.errors.len()), (1, 1));

    let (dividend_count,): (i64,) = db::query(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one::<(i64,), _>(&pool)
    .await
    .expect("dividends の件数取得に失敗");
    assert_eq!(dividend_count, 1);
}

/// 数量 0 の行を含む CSV は、その行だけ行エラーになり残りは取り込まれる。
/// DB の CHECK 違反で取込全体が HTTP 500 にならないことと、プレビューでも行エラーになることを確かめる。
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
#[expect(
    clippy::too_many_lines,
    reason = "一続きの確認を1つのテストで順に読めるようにする"
)]
async fn csv_upload_zero_shares_is_row_error_and_keeps_valid_rows() {
    use backend::services::dividend::DividendDomain;
    use backend::services::domestic_stock::DomesticStockDomain;
    use backend::services::mutualfund::MutualfundDomain;

    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let dividend_csv = concat!(
        "入金日,商品,口座,銘柄コード,銘柄,受取通貨,単価[円/現地通貨],数量[株/口],配当・分配金合計（税引前）[円/現地通貨],税額合計[円/現地通貨],受取金額[円/現地通貨]\n",
        "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"8592\",\"テスト配当\",\"円\",\"90.00\",\"200\",\"18000\",\"3656\",\"14344\"\n",
        "\"2025/12/09\",\"国内株式\",\"特定・一般\",\"8593\",\"テスト配当ゼロ\",\"円\",\"90.00\",\"0\",\"18000\",\"3656\",\"14344\""
    );
    let preview =
        DividendDomain::preview_csv(dividend_csv.as_bytes()).expect("配当プレビューは通る");
    assert_eq!(
        (
            preview.total_rows,
            preview.valid_rows,
            preview.errors.len(),
            preview
                .errors
                .first()
                .is_some_and(|error| error.message.contains("0より大きい値")),
        ),
        (2, 1, 1, true)
    );
    let res = DividendDomain::upload_csv(
        &pool,
        user_id,
        dividend_csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("配当は0行があっても部分成功する");
    assert_eq!((res.inserted, res.errors.len()), (1, 1));
    let (count,): (i64,) = db::query(
        "SELECT COUNT(*) FROM dividends WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one::<(i64,), _>(&pool)
    .await
    .expect("dividends の件数取得に失敗");
    assert_eq!(count, 1);

    let domestic_csv = concat!(
        "約定日,受渡日,銘柄コード,銘柄名,口座,信用区分,取引,数量[株],売却/決済単価[円],売却/決済額[円],平均取得価額[円],実現損益[円]\n",
        "\"2026/02/09\",\"2026/02/12\",\"9902\",\"架空エネルギー\",\"特定\",\"-\",\"売付\",\"100\",\"1500.0\",\"150000\",\"1400.00\",\"10000\"\n",
        "\"2026/02/09\",\"2026/02/12\",\"9903\",\"架空ゼロ\",\"特定\",\"-\",\"売付\",\"0\",\"1500.0\",\"150000\",\"1400.00\",\"10000\""
    );
    let preview = DomesticStockDomain::preview_csv(domestic_csv.as_bytes())
        .expect("国内株式プレビューは通る");
    assert_eq!(
        (
            preview.total_rows,
            preview.valid_rows,
            preview.errors.len(),
            preview
                .errors
                .first()
                .is_some_and(|error| error.message.contains("0より大きい値")),
        ),
        (2, 1, 1, true)
    );
    let res = DomesticStockDomain::upload_csv(
        &pool,
        user_id,
        domestic_csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("国内株式は0行があっても部分成功する");
    assert_eq!((res.inserted, res.errors.len()), (1, 1));
    let (count,): (i64,) = db::query(
        "SELECT COUNT(*) FROM domestic_stocks WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one::<(i64,), _>(&pool)
    .await
    .expect("domestic_stocks の件数取得に失敗");
    assert_eq!(count, 1);

    let mutualfund_csv = concat!(
        "約定日,受渡日,ファンド名,分配金,口座,取引,数量[口],為替レート［円］,解約単価［円］,解約額［円］,平均取得価額［円］,実現損益［円］\n",
        "\"2022/10/28\",\"2022/11/2\",\"架空インデックス 米国株式\",\"再投資型\",\"特定\",\"解約\",\"1000\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\"\n",
        "\"2022/10/28\",\"2022/11/2\",\"架空ゼロファンド\",\"再投資型\",\"特定\",\"解約\",\"0\",\"1\",\"12000\",\"12000000\",\"10000\",\"600000\""
    );
    let preview =
        MutualfundDomain::preview_csv(mutualfund_csv.as_bytes()).expect("投信プレビューは通る");
    assert_eq!(
        (
            preview.total_rows,
            preview.valid_rows,
            preview.errors.len(),
            preview
                .errors
                .first()
                .is_some_and(|error| error.message.contains("0より大きい値")),
        ),
        (2, 1, 1, true)
    );
    let res = MutualfundDomain::upload_csv(
        &pool,
        user_id,
        mutualfund_csv.as_bytes(),
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("投信は0行があっても部分成功する");
    assert_eq!((res.inserted, res.errors.len()), (1, 1));
    let (count,): (i64,) = db::query(
        "SELECT COUNT(*) FROM mutualfunds WHERE user_id = $1",
        vec![Bind::from(user_id)],
    )
    .fetch_one::<(i64,), _>(&pool)
    .await
    .expect("mutualfunds の件数取得に失敗");
    assert_eq!(count, 1);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_kind_stats_queries_all_five_tables() {
    let (pool, _node) = start_test_pool().await;
    let user_id = UserId::from(Uuid::new_v4());

    let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
        .await
        .expect("5種類すべてのテーブルを検索できる");

    let kinds: Vec<&str> = stats.kinds.iter().map(|stat| stat.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "assetbalance",
            "fundbalance",
            "dividend",
            "domesticstock",
            "mutualfund"
        ]
    );
    assert!(stats.kinds.iter().all(|stat| stat.count == 0));
    assert!(
        stats
            .kinds
            .iter()
            .all(|stat| stat.date_from.is_none() && stat.date_to.is_none())
    );
    assert!(
        stats
            .kinds
            .iter()
            .all(|stat| stat.latest_imported_at.is_none())
    );
}

fn assert_list_period(
    stat: &CsvKindStat,
    dates: impl Iterator<Item = Date> + Clone,
    expected: (&str, &str),
) {
    let first = dates.clone().min().map(|date| date.to_string());
    let last = dates.max().map(|date| date.to_string());
    assert_eq!(
        first.as_deref().zip(last.as_deref()),
        Some(expected),
        "{}",
        stat.kind
    );
    assert_eq!(stat.count, 2, "{}", stat.kind);
    assert_eq!(stat.date_from, first, "{}", stat.kind);
    assert_eq!(stat.date_to, last, "{}", stat.kind);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_kind_stats_match_balance_list_dates() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let day = time::macros::date!(2024 - 03 - 20);
    let mut second = common::make_asset_item("9902");
    second.account = "NISA".parse().unwrap();
    let assets = [common::make_asset_item("9901"), second];
    asset_balance_svc::bulk_create(&pool, user, &assets, RowLimit::new(10))
        .await
        .unwrap();
    common::set_asset_imported_at(&pool, user, day.midnight().assume_utc()).await;
    let unpriced = stats::collect_csv_kind_stats(&pool, user).await.unwrap();
    let asset = &unpriced.kinds[CsvKind::AssetBalance.index()];
    assert_eq!(asset.count, 2);
    assert!(asset.date_from.is_none() && asset.date_to.is_none());

    stock_price::apply_close_price(
        &pool,
        &"9901".parse().unwrap(),
        &ClosePrice {
            close: dec!(1000),
            as_of: day,
            prev_close: None,
            split: None,
        },
    )
    .await
    .unwrap();

    for name in ["架空共有ファンド", "架空積立ファンド"] {
        common::insert_fund_row(
            &pool,
            user,
            name,
            dec!(10000),
            dec!(10000),
            dec!(10000),
            None,
            dec!(10000),
            dec!(0),
            day,
            day.midnight().assume_utc(),
        )
        .await;
    }
    db::query(
        "INSERT INTO fund_codes SELECT fund_name_normalize($1), '90000001', $1",
        vec![Bind::from("架空共有ファンド")],
    )
    .execute(&pool)
    .await
    .unwrap();
    common::put_fund_price(
        &pool,
        "90000001",
        "11000",
        "100",
        time::macros::date!(2024 - 03 - 22),
    )
    .await;

    let assets = search::search::<asset_balance_svc::AssetBalanceDomain>(
        &pool,
        user,
        common::default_asset_balance_search_params(),
    )
    .await
    .unwrap();
    let funds = search::search::<fund_balance::FundBalanceDomain>(
        &pool,
        user,
        backend::models::fund_balance::FundBalanceSearchQueryParams::default(),
    )
    .await
    .unwrap();
    let stats = stats::collect_csv_kind_stats(&pool, user).await.unwrap();
    self::assert_list_period(
        &stats.kinds[CsvKind::AssetBalance.index()],
        assets.data.iter().filter_map(|row| row.price_as_of),
        ("2024-03-20", "2024-03-20"),
    );
    self::assert_list_period(
        &stats.kinds[CsvKind::FundBalance.index()],
        funds.data.iter().map(|row| row.price_as_of),
        ("2024-03-20", "2024-03-22"),
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn domestic_yearly_tax_refunds_losses_before_filtering_and_pagination() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let csv = format!(
        "{}\n\
         2026/06/01,2026/06/03,9902,架空電力,特定,-,売付,100,1200,120000,2100,-90000\n\
         2026/01/05,2026/01/07,9901,架空水産,特定,-,売付,100,2000,200000,1000,100000",
        shared::csv_columns::DOMESTIC_STOCK_HEADER
    );
    domestic_stock_svc::DomesticStockDomain::upload_csv(
        &pool,
        user,
        csv.as_bytes(),
        RowLimit::new(10),
    )
    .await
    .unwrap();
    let mut params = common::default_domestic_stock_search_params();
    params.search.include_summary = Some(true);
    let all =
        search::search::<domestic_stock_svc::DomesticStockDomain>(&pool, user, params.clone())
            .await
            .unwrap();
    let total = all.summary.unwrap();
    assert_eq!(total.total_taxes, dec!(2031));
    assert_eq!(total.total_realized_profit_and_loss_after_tax, dec!(7969));
    assert_eq!(all.data[1].taxes, dec!(20315));
    assert_eq!(all.data[0].taxes, dec!(-18284));
    assert_eq!(all.data[0].realized_profit_and_loss_after_tax, dec!(-71716));

    params.search.pagination.per_page = Some(1);
    let page =
        search::search::<domestic_stock_svc::DomesticStockDomain>(&pool, user, params.clone())
            .await
            .unwrap();
    assert_eq!(page.data.len(), 1);
    assert_eq!(page.data[0].taxes, all.data[0].taxes);
    assert_eq!(page.summary.unwrap(), total);

    params.search.year_month = Some("2026-06".into());
    params.security_code = Some("9902".into());
    let june = search::search::<domestic_stock_svc::DomesticStockDomain>(&pool, user, params)
        .await
        .unwrap();
    assert_eq!(june.total, 1);
    assert_eq!(june.data[0].taxes, all.data[0].taxes);
    assert_eq!(june.summary.unwrap().total_taxes, dec!(-18284));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn mutualfund_yearly_tax_uses_settlement_year_before_search() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let csv = format!(
        "{}\n\
         2025/12/22,2025/12/26,前年分,,特定,解約,1,1,1,1,1,-100000\n\
         2025/12/29,2026/01/05,架空投信甲,,特定,解約,1,1,1,1,1,100000\n\
         2026/06/01,2026/06/05,架空投信乙,,特定,解約,1,1,1,1,1,-90000\n\
         2026/07/01,2026/07/06,架空投信丙,,特定,解約,1,1,1,1,1,-20000\n\
         2026/08/03,2026/08/07,架空投信丁,,特定,解約,1,1,1,1,1,5000",
        shared::csv_columns::MUTUALFUND_HEADER
    );
    mutualfund_svc::MutualfundDomain::upload_csv(&pool, user, csv.as_bytes(), RowLimit::new(10))
        .await
        .unwrap();
    let mut params = common::default_mutualfund_search_params();
    params.search.include_summary = Some(true);
    let all = search::search::<mutualfund_svc::MutualfundDomain>(&pool, user, params.clone())
        .await
        .unwrap();
    assert_eq!(all.summary.unwrap().total_taxes, dec!(0));
    assert_eq!(
        all.data.iter().map(|row| row.taxes).collect::<Vec<_>>(),
        [dec!(0), dec!(-2031), dec!(-18284), dec!(20315), dec!(0)]
    );
    params.fund_name = Some("架空投信乙".into());
    let filtered = search::search::<mutualfund_svc::MutualfundDomain>(&pool, user, params)
        .await
        .unwrap();
    assert_eq!(filtered.data[0].taxes, dec!(-18284));
    assert_eq!(
        filtered
            .summary
            .unwrap()
            .total_realized_profit_and_loss_after_tax,
        dec!(-71716)
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_kind_stats_match_receipt_list_dates() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let mut dividend = common::make_dividend_item("9901");
    dividend.settlement_date = time::macros::date!(2023 - 12 - 28);
    dividend.account = "NISA".parse().unwrap();
    let dividends = [dividend, common::make_dividend_item("9901")];
    dividend_svc::bulk_create(&pool, user, &dividends, limit)
        .await
        .unwrap();
    let mut stock = common::make_domestic_stock_item("9901");
    stock.trade_date = time::macros::date!(2024 - 03 - 18);
    let stocks = [stock, common::make_domestic_stock_item("9902")];
    domestic_stock_svc::bulk_create(&pool, user, &stocks, limit)
        .await
        .unwrap();
    let mut fund = common::make_mutualfund_item("架空投信甲");
    fund.trade_date = time::macros::date!(2024 - 03 - 21);
    let funds = [fund, common::make_mutualfund_item("架空投信乙")];
    mutualfund_svc::bulk_create(&pool, user, &funds, limit)
        .await
        .unwrap();

    let dividends = search::search::<dividend_svc::DividendDomain>(
        &pool,
        user,
        common::default_dividend_search_params(),
    )
    .await
    .unwrap();
    let stocks = search::search::<domestic_stock_svc::DomesticStockDomain>(
        &pool,
        user,
        common::default_domestic_stock_search_params(),
    )
    .await
    .unwrap();
    let funds = search::search::<mutualfund_svc::MutualfundDomain>(
        &pool,
        user,
        common::default_mutualfund_search_params(),
    )
    .await
    .unwrap();
    let stats = stats::collect_csv_kind_stats(&pool, user).await.unwrap();
    self::assert_list_period(
        &stats.kinds[CsvKind::Dividend.index()],
        dividends.data.iter().map(|row| row.settlement_date),
        ("2023-12-28", "2024-03-25"),
    );
    self::assert_list_period(
        &stats.kinds[CsvKind::DomesticStock.index()],
        stocks.data.iter().map(|row| row.trade_date),
        ("2024-03-18", "2024-03-20"),
    );
    self::assert_list_period(
        &stats.kinds[CsvKind::MutualFund.index()],
        funds.data.iter().map(|row| row.trade_date),
        ("2024-03-20", "2024-03-21"),
    );
}

fn csv_import_cases() -> [(&'static str, &'static str, String, bool); 5] {
    let fund_csv = concat!(
        "投資信託種別,口座区分,ファンド,分配金コース,保有数量[口],平均取得価額[円],取得総額[円],基準価額[円],時価評価額[円],評価損益[円]\n",
        "投資信託,特定,架空長期積立ファンド,再投資型,10000,10000,10000,11000,11000,1000"
    );

    [
        (
            "dividend",
            "/api/v1/dividend-imports",
            make_dividend_csv().replace("テスト配当", "架空配当"),
            false,
        ),
        (
            "domesticstock",
            "/api/v1/domestic-stock-imports",
            make_domestic_stock_csv().to_string(),
            false,
        ),
        (
            "mutualfund",
            "/api/v1/mutual-fund-imports",
            make_mutualfund_csv().to_string(),
            false,
        ),
        (
            "assetbalance",
            "/api/v1/asset-balance-imports",
            make_asset_balance_csv(),
            true,
        ),
        (
            "fundbalance",
            "/api/v1/fund-balance-imports",
            fund_csv.to_string(),
            true,
        ),
    ]
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_import_history_failure_rolls_back_all_five_kinds() {
    let (pool, _node) = start_test_pool().await;
    let (app, user_id, session) = csv_test_app(&pool).await;
    let cases = csv_import_cases();
    for (kind, path, csv, _) in &cases {
        let first = post_csv(&app, session, path, csv).await;
        assert_eq!(first.status(), StatusCode::CREATED, "{kind}");
    }
    let snapshot = db::query_as::<(String, OffsetDateTime)>(
        "SELECT d.kind || '/' || d.name, h.last_imported_at FROM (
           SELECT 'dividend' AS kind, security_name AS name FROM dividends WHERE user_id = $1
           UNION ALL SELECT 'domesticstock', security_name FROM domestic_stocks WHERE user_id = $1
           UNION ALL SELECT 'mutualfund', fund_name FROM mutualfunds WHERE user_id = $1
           UNION ALL SELECT 'assetbalance', security_name FROM asset_balances WHERE user_id = $1
           UNION ALL SELECT 'fundbalance', fund_name FROM fund_balances WHERE user_id = $1
         ) d JOIN csv_import_history h ON h.user_id = $1 AND h.kind = d.kind
         ORDER BY d.kind, d.name",
        vec![Bind::from(user_id)],
    );
    let before = snapshot.fetch_all(&pool).await.unwrap();
    assert_eq!(before.len(), cases.len());

    db::query(
        "REVOKE INSERT, UPDATE ON csv_import_history FROM app_restricted",
        vec![],
    )
    .execute(&pool)
    .await
    .unwrap();
    for (kind, path, csv, _) in cases {
        let changed = csv.replace("架空", "変更後");
        assert_ne!(csv, changed, "{kind}");
        let response = post_csv(&app, session, path, &changed).await;
        assert_eq!(
            response.status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "{kind}"
        );
    }
    let after = snapshot.fetch_all(&pool).await.unwrap();
    assert_eq!(after, before);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_import_success_updates_history_when_no_rows_are_inserted() {
    let (pool, _node) = start_test_pool().await;
    let (app, user_id, session) = csv_test_app(&pool).await;
    let old_timestamp = OffsetDateTime::now_utc() - time::Duration::days(3);

    for (kind, path, csv, replaces) in csv_import_cases() {
        let first = post_csv(&app, session, path, &csv).await;
        assert_eq!(first.status(), StatusCode::CREATED, "{kind}");
        let recorded: Option<time::OffsetDateTime> = db::query_scalar(
            "SELECT last_imported_at FROM csv_import_history WHERE user_id = $1 AND kind = $2",
            vec![Bind::from(user_id), Bind::from(kind)],
        )
        .fetch_optional(&pool)
        .await
        .unwrap();
        assert!(recorded.is_some(), "{kind} の初回成功時刻が記録される");

        db::query(
            "UPDATE csv_import_history SET last_imported_at = $3 WHERE user_id = $1 AND kind = $2",
            vec![
                Bind::from(user_id),
                Bind::from(kind),
                Bind::from(old_timestamp),
            ],
        )
        .execute(&pool)
        .await
        .unwrap();
        let response = post_csv(&app, session, path, &csv).await;
        assert_eq!(response.status(), StatusCode::CREATED, "{kind}");
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let result: CsvUploadResponse = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            (result.inserted, result.skipped),
            if replaces { (1, 0) } else { (0, 1) },
            "{kind}"
        );
        assert!(result.errors.is_empty(), "{kind}: {:?}", result.errors);

        let last_imported_at: time::OffsetDateTime = db::query_scalar(
            "SELECT last_imported_at FROM csv_import_history WHERE user_id = $1 AND kind = $2",
            vec![Bind::from(user_id), Bind::from(kind)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(last_imported_at > old_timestamp, "{kind}");
        let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
            .await
            .unwrap();
        assert_eq!(csv_kind_timestamp(&stats, kind), last_imported_at, "{kind}");
        assert_eq!(
            stats
                .kinds
                .iter()
                .find(|stat| stat.kind == kind)
                .unwrap()
                .count,
            1
        );
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_import_partial_success_records_history_but_all_invalid_rows_do_not() {
    let (pool, _node) = start_test_pool().await;
    let (app, user_id, session) = csv_test_app(&pool).await;
    for (kind, path, csv, replaces) in csv_import_cases() {
        if replaces {
            continue;
        }
        let (header, row) = csv.split_once('\n').unwrap();
        let (_, fields) = row.split_once(',').unwrap();
        let invalid = format!("不正な日付,{fields}");
        let history = db::query_scalar::<OffsetDateTime>(
            "SELECT last_imported_at FROM csv_import_history WHERE user_id = $1 AND kind = $2",
            vec![Bind::from(user_id), Bind::from(kind)],
        );
        for (input, inserted, error_row) in [
            (format!("{csv}\n{invalid}"), 1, 2),
            (format!("{header}\n{invalid}"), 0, 1),
        ] {
            let before = history.fetch_optional(&pool).await.unwrap();
            let response = post_csv(&app, session, path, &input).await;
            assert_eq!(response.status(), StatusCode::CREATED, "{kind}");
            let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
            let result: CsvUploadResponse = serde_json::from_slice(&body).unwrap();
            assert_eq!((result.inserted, result.skipped), (inserted, 0), "{kind}");
            assert_eq!(result.errors.len(), 1, "{kind}");
            assert_eq!(result.errors[0].row, error_row, "{kind}");
            let after = history.fetch_one(&pool).await.unwrap();
            if inserted == 0 {
                assert_eq!(Some(after), before, "{kind}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_import_failure_does_not_update_history() {
    let (pool, _node) = start_test_pool().await;
    let (app, user_id, session) = csv_test_app(&pool).await;
    let old_timestamp = OffsetDateTime::parse("2026-10-24T02:15:00Z", &Rfc3339).unwrap();

    for (kind, path, csv, expected_status) in [
        (
            "assetbalance",
            "/api/v1/asset-balance-imports",
            asset_balance_csv(&[]),
            StatusCode::BAD_REQUEST,
        ),
        (
            "fundbalance",
            "/api/v1/fund-balance-imports",
            "投資信託種別,口座区分,ファンド\n".to_string(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "domesticstock",
            "/api/v1/domestic-stock-imports",
            String::new(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "mutualfund",
            "/api/v1/mutual-fund-imports",
            String::new(),
            StatusCode::BAD_REQUEST,
        ),
        (
            "dividend",
            "/api/v1/dividend-imports",
            make_dividend_csv().replace("18000", "不正値"),
            StatusCode::CREATED,
        ),
    ] {
        db::query(
            "INSERT INTO csv_import_history (user_id, kind, last_imported_at) VALUES ($1, $2, $3)",
            vec![
                Bind::from(user_id),
                Bind::from(kind),
                Bind::from(old_timestamp),
            ],
        )
        .execute(&pool)
        .await
        .unwrap();
        let response = post_csv(&app, session, path, &csv).await;
        assert_eq!(response.status(), expected_status, "{kind}");
        if expected_status == StatusCode::CREATED {
            let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
            let result: CsvUploadResponse = serde_json::from_slice(&body).unwrap();
            assert_eq!((result.inserted, result.skipped), (0, 0));
            assert_ne!(result.errors, [] as [shared::csv_import::CsvRowError; 0]);
        }
        let last_imported_at: time::OffsetDateTime = db::query_scalar(
            "SELECT last_imported_at FROM csv_import_history WHERE user_id = $1 AND kind = $2",
            vec![Bind::from(user_id), Bind::from(kind)],
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(last_imported_at, old_timestamp, "{kind}");
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_kind_stats_falls_back_to_latest_created_at_without_history() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    let expected = OffsetDateTime::parse("2026-10-24T02:15:00Z", &Rfc3339).unwrap();

    dividend_svc::bulk_create(
        &pool,
        user_id,
        &[make_dividend_item("9908"), make_dividend_item("9909")],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("配当データを作成できる");
    db::query(
        "UPDATE dividends SET created_at = CASE WHEN security_code = '9908' THEN $2 ELSE $2 - INTERVAL '1 day' END WHERE user_id = $1",
        vec![Bind::from(user_id), Bind::from(expected)],
    )
    .execute(&pool)
    .await
    .expect("created_at を固定できる");

    let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
        .await
        .expect("統計を取得できる");
    assert_eq!(csv_kind_timestamp(&stats, "dividend"), expected);
    assert_eq!(
        stats
            .kinds
            .iter()
            .find(|stat| stat.kind == "dividend")
            .unwrap()
            .count,
        2
    );
    let recorded = expected - time::Duration::days(2);
    db::query(
        "INSERT INTO csv_import_history (user_id, kind, last_imported_at) VALUES ($1, $2, $3)",
        vec![
            Bind::from(user_id),
            Bind::from("dividend"),
            Bind::from(recorded),
        ],
    )
    .execute(&pool)
    .await
    .unwrap();
    let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
        .await
        .unwrap();
    assert_eq!(csv_kind_timestamp(&stats, "dividend"), recorded);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_import_history_is_scoped_by_user() {
    let (pool, _node) = start_test_pool().await;
    let (app, first_user, session) = csv_test_app(&pool).await;
    let second_user = create_test_user(&pool).await;
    let first_timestamp = OffsetDateTime::parse("2026-10-24T02:15:00Z", &Rfc3339).unwrap();
    let second_timestamp = OffsetDateTime::parse("2026-10-27T04:30:00Z", &Rfc3339).unwrap();

    for (user_id, timestamp) in [
        (first_user, first_timestamp),
        (second_user, second_timestamp),
    ] {
        dividend_svc::bulk_create(
            &pool,
            user_id,
            &[make_dividend_item("9908")],
            RowLimit::new(i64::MAX),
        )
        .await
        .expect("ユーザー別の配当データを作成できる");
        db::query(
            "INSERT INTO csv_import_history (user_id, kind, last_imported_at) VALUES ($1, $2, $3) ON CONFLICT (user_id, kind) DO UPDATE SET last_imported_at = EXCLUDED.last_imported_at",
            vec![
                Bind::from(user_id),
                Bind::from("dividend"),
                Bind::from(timestamp),
            ],
        )
        .execute(&pool)
        .await
        .expect("ユーザー別の履歴を作成できる");
    }

    let first_stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, first_user)
        .await
        .expect("1人目の統計を取得できる");
    let second_stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, second_user)
        .await
        .expect("2人目の統計を取得できる");

    assert_eq!(
        csv_kind_timestamp(&first_stats, "dividend"),
        first_timestamp
    );
    assert_eq!(
        csv_kind_timestamp(&second_stats, "dividend"),
        second_timestamp
    );
    let response = post_csv(
        &app,
        session,
        "/api/v1/dividend-imports",
        make_dividend_csv(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let first_stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, first_user)
        .await
        .unwrap();
    let second_stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, second_user)
        .await
        .unwrap();
    assert!(csv_kind_timestamp(&first_stats, "dividend") > first_timestamp);
    assert_eq!(
        csv_kind_timestamp(&second_stats, "dividend"),
        second_timestamp
    );
    assert!(
        first_stats
            .kinds
            .iter()
            .filter(|stat| stat.kind != "dividend")
            .all(|stat| stat.latest_imported_at.is_none())
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn csv_kind_stats_ignores_history_after_delete_all() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;
    dividend_svc::bulk_create(
        &pool,
        user_id,
        &[make_dividend_item("9908")],
        RowLimit::new(i64::MAX),
    )
    .await
    .expect("配当データを作成できる");
    let recorded = OffsetDateTime::parse("2026-10-24T02:15:00Z", &Rfc3339).unwrap();
    db::query(
        "INSERT INTO csv_import_history (user_id, kind, last_imported_at) VALUES ($1, $2, $3)",
        vec![
            Bind::from(user_id),
            Bind::from("dividend"),
            Bind::from(recorded),
        ],
    )
    .execute(&pool)
    .await
    .unwrap();
    let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
        .await
        .unwrap();
    assert_eq!(csv_kind_timestamp(&stats, "dividend"), recorded);

    bulk::delete_all::<dividend_svc::DividendDomain>(&pool, user_id)
        .await
        .expect("全削除できる");
    let stats = backend::services::csv::stats::collect_csv_kind_stats(&pool, user_id)
        .await
        .unwrap();
    let dividend = stats
        .kinds
        .iter()
        .find(|stat| stat.kind == "dividend")
        .unwrap();
    assert_eq!(dividend.count, 0);
    assert!(dividend.latest_imported_at.is_none());
}

/// CSV 取り込み SQL の性能計測。架空データ1万行で UNNEST 取り込みと
/// facets(ARRAY_AGG 含む)の所要時間を報告する。行・件数・並び順は変えない
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
#[expect(
    clippy::too_many_lines,
    reason = "一続きの確認を1つのテストで順に読めるようにする"
)]
async fn csv_import_perf_10k_reports_timing() {
    let (pool, _node) = start_test_pool().await;
    let user_id = create_test_user(&pool).await;

    let base = Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 1).unwrap();
    let items: Vec<CreateDividendRequest> = (0..10_000)
        .map(|i| {
            let code = format!("C{:04}", i % 100);
            CreateDividendRequest {
                settlement_date: base + time::Duration::days(i / 100),
                product: "国内株式".to_string(),
                account: "特定".parse().unwrap(),
                security_code: code.clone(),
                security_name: format!("架空銘柄{:03}_{:05}", i % 200, i),
                unit_price: dec!(100.0),
                shares: dec!(100.0) + rust_decimal::Decimal::from(i),
                dividends_before_tax: dec!(1000.0) + rust_decimal::Decimal::from(i),
                taxes: dec!(203.0),
                net_amount_received: dec!(797.0) + rust_decimal::Decimal::from(i),
            }
        })
        .collect();

    let start = std::time::Instant::now();
    let created = dividend_svc::bulk_create(&pool, user_id, &items, RowLimit::new(i64::MAX))
        .await
        .expect("10k bulk_create");
    let import_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(created.inserted, 10_000);
    assert_eq!(created.skipped, 0);

    let mut params = default_dividend_search_params();
    params.search.include_facets = Some(true);
    let start = std::time::Instant::now();
    let res = domain_search::<dividend_svc::DividendDomain>(&pool, user_id, params)
        .await
        .expect("10k facets search");
    let facets_ms = start.elapsed().as_secs_f64() * 1000.0;
    let facets = res.facets.expect("facets 必須");
    assert_eq!(res.total, 10_000);
    assert_eq!(facets.securities.expect("securities").len(), 100);

    eprintln!("perf: import_10k_ms={import_ms:.1} facets_ms={facets_ms:.1}");

    let ds_items: Vec<CreateDomesticStockRequest> = (0..10_000)
        .map(|i| CreateDomesticStockRequest {
            trade_date: base + time::Duration::days(i),
            settlement_date: base + time::Duration::days(i),
            security_code: format!("D{:04}", i % 100).parse().unwrap(),
            security_name: format!("架空銘柄D{:03}_{:05}", i % 200, i),
            account: "特定".parse().unwrap(),
            shares: dec!(100.0) + rust_decimal::Decimal::from(i),
            asked_price: dec!(1000.0),
            proceeds: dec!(100000.0) + rust_decimal::Decimal::from(i),
            purchase_price: dec!(90000.0),
            realized_profit_and_loss: dec!(10000.0) + rust_decimal::Decimal::from(i),
            taxes: dec!(2030.0),
            realized_profit_and_loss_after_tax: dec!(7970.0) + rust_decimal::Decimal::from(i),
        })
        .collect();

    let start = std::time::Instant::now();
    let ds_created =
        domestic_stock_svc::bulk_create(&pool, user_id, &ds_items, RowLimit::new(i64::MAX))
            .await
            .expect("10k domestic bulk_create");
    let ds_import_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(ds_created.inserted, 10_000);

    let mut ds_params = default_domestic_stock_search_params();
    ds_params.search.include_facets = Some(true);
    let start = std::time::Instant::now();
    let ds_res =
        domain_search::<domestic_stock_svc::DomesticStockDomain>(&pool, user_id, ds_params)
            .await
            .expect("10k domestic facets search");
    let ds_facets_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(ds_res.total, 10_000);

    eprintln!(
        "perf: domestic_import_10k_ms={ds_import_ms:.1} domestic_facets_ms={ds_facets_ms:.1}"
    );

    let plans: Vec<(String,)> = db::query(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT slot, value, value AS label, count FROM (SELECT CASE WHEN GROUPING(product) = 0 THEN 0 WHEN GROUPING(account) = 0 THEN 1 WHEN GROUPING(security_code) = 0 THEN 2 ELSE 5 END AS slot, COALESCE(product, account, security_code) AS value, COUNT(*) AS count FROM dividends WHERE user_id = $1 \
         GROUP BY GROUPING SETS ((product), (account), (security_code), ())) AS aggregates ORDER BY slot, value",
        vec![Bind::from(user_id)],
    )
    .fetch_all(&pool)
    .await
    .expect("EXPLAIN aggregates");
    for (line,) in &plans {
        eprintln!("plan(aggregates): {line}");
    }

    let plans: Vec<(String,)> = db::query(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT DISTINCT ON (security_code) security_code, security_name FROM dividends WHERE user_id = $1 ORDER BY security_code, settlement_date DESC, id DESC",
        vec![Bind::from(user_id)],
    )
    .fetch_all(&pool)
    .await
    .expect("EXPLAIN latest names");
    for (line,) in &plans {
        eprintln!("plan(latest_names): {line}");
    }

    let plans: Vec<(String,)> = db::query(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT product AS value, product AS label, COUNT(*) AS count \
         FROM dividends WHERE user_id = $1 GROUP BY product ORDER BY product ASC",
        vec![Bind::from(user_id)],
    )
    .fetch_all(&pool)
    .await
    .expect("EXPLAIN products");
    for (line,) in &plans {
        eprintln!("plan(products): {line}");
    }

    let plans: Vec<(String,)> = db::query(
        "EXPLAIN (ANALYZE, BUFFERS) INSERT INTO dividends (user_id, settlement_date, product, \
         account, security_code, security_name, unit_price, shares, dividends_before_tax, taxes, \
         net_amount_received, content_hash, occurrence_index) SELECT $1::uuid, $2::date, $3::text, $4::text, $5::text, $6::text, \
         $7::numeric, $8::numeric, $9::numeric, $10::numeric, $11::numeric, 'dummyhash', 99 \
         ON CONFLICT (user_id, content_hash, occurrence_index) DO NOTHING",
        vec![
            Bind::from(user_id),
            Bind::from(base),
            Bind::from("国内株式"),
            Bind::from("特定"),
            Bind::from("C0000"),
            Bind::from("架空銘柄000_explain"),
            Bind::from(dec!(100.0)),
            Bind::from(dec!(100.0)),
            Bind::from(dec!(1000.0)),
            Bind::from(dec!(203.0)),
            Bind::from(dec!(797.0)),
        ],
    )
    .fetch_all(&pool)
    .await
    .expect("EXPLAIN insert");
    for (line,) in &plans {
        eprintln!("plan(insert): {line}");
    }
}

/// 楽天証券が出力する文字コード・題名の行・合計の行・「-」・重複した約定を、そのまま取り込めること
#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn rakuten_shaped_files_import_all_rows_and_amounts() {
    macro_rules! upload {
        ($pool:expr, $user:expr, $domain:ty, $file:literal) => {{
            let bytes = include_bytes!(concat!("fixtures/rakuten/", $file));
            let limit = RowLimit::new(i64::MAX);
            let result = <$domain>::upload_csv($pool, $user, bytes, limit)
                .await
                .unwrap();
            assert_eq!(result.errors, [], $file);
            result.inserted
        }};
    }
    let (pool, _node) = start_test_pool().await;
    let user = create_test_user(&pool).await;
    let inserted = [
        upload!(
            &pool,
            user,
            dividend_svc::DividendDomain,
            "dividendlist.csv"
        ),
        upload!(
            &pool,
            user,
            domestic_stock_svc::DomesticStockDomain,
            "realized_pl_jp.csv"
        ),
        upload!(
            &pool,
            user,
            mutualfund_svc::MutualfundDomain,
            "realized_pl_invst.csv"
        ),
        upload!(
            &pool,
            user,
            asset_balance_svc::AssetBalanceDomain,
            "assetbalance_jp.csv"
        ),
        upload!(
            &pool,
            user,
            fund_balance::FundBalanceDomain,
            "assetbalance_invst.csv"
        ),
    ];
    assert_eq!(inserted, [4, 3, 2, 2, 4]);

    let amounts = db::query(
        "SELECT ARRAY[ \
            (SELECT SUM(net_amount_received) FROM dividends WHERE user_id = $1), \
            (SELECT SUM(realized_profit_and_loss) FROM domestic_stocks WHERE user_id = $1), \
            (SELECT SUM(realized_profit_and_loss) FROM mutualfunds WHERE user_id = $1), \
            (SELECT SUM(shares * current_price) FROM asset_balances_view WHERE user_id = $1), \
            (SELECT SUM(market_value) FROM fund_balances_view WHERE user_id = $1), \
            (SELECT COUNT(*) FROM fund_balances_view WHERE user_id = $1 AND NOT nav_is_latest) \
         ]::bigint[]",
        vec![Bind::from(user)],
    )
    .fetch_one::<(Vec<i64>,), _>(&pool)
    .await
    .unwrap();
    assert_eq!(amounts.0, [10_572, 17_100, 65_000, 337_500, 3_030_000, 0]);
}
