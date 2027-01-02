use axum::{
    body::{self, Body},
    http::{Request, StatusCode},
};
use backend::{
    db::{self, Bind},
    errors::ApiError,
    models::{
        domestic_stock::DomesticStockSearchQueryParams, mutualfund::MutualfundSearchQueryParams,
    },
    services::{
        asset_balance, dividend,
        domain::{bulk::RowLimit, search},
        domestic_stock, mutualfund, security_performance,
    },
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde_json::Value;
use shared::security_performance::{
    AccountPerformance, Holding, SecurityKind, SecurityPerformanceResponse,
};
use shared::value::{Account, UserId};
use time::{Date, Month, OffsetDateTime, macros};
use tower::ServiceExt;
use uuid::Uuid;

mod common;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

async fn get_json(
    app: &axum::Router,
    session: backend::services::auth::SessionToken,
    path: &str,
    status: StatusCode,
) -> TestResult<Value> {
    let response = app
        .clone()
        .oneshot(
            Request::get(format!("/api/v1/{path}"))
                .header("cookie", format!("__Host-session_token={session}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), status, "{path}");
    let bytes = body::to_bytes(response.into_body(), 100_000).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn stock_yen_rounding_before_aggregation() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    let mut rows = [("9911", 3), ("9912", 5)].map(|(code, shares)| {
        let mut row = common::make_asset_item(code);
        row.shares = shares.into();
        row.current_price = dec!(100.5);
        row.average_purchase_price = dec!(100);
        row.total_purchase_amount = row.shares * row.average_purchase_price;
        row
    });
    asset_balance::bulk_create(&pool, user, &rows, RowLimit::new(100)).await?;
    let stocks = get_json(
        &app,
        session,
        "asset-balances?include_summary=true",
        StatusCode::OK,
    )
    .await?;
    let performance = get_json(&app, session, "security-performance", StatusCode::OK).await?;
    for row in &mut rows {
        row.total_purchase_amount += dec!(0.5);
    }
    asset_balance::bulk_create(&pool, user, &rows, RowLimit::new(100)).await?;
    let fractional = get_json(
        &app,
        session,
        "asset-balances?include_summary=true",
        StatusCode::OK,
    )
    .await?;
    let fractional: shared::domain::AssetBalanceSummary =
        serde_json::from_value(fractional["summary"].clone())?;
    assert_eq!(fractional.total_market_value, dec!(805));
    assert_eq!(fractional.priced_purchase_amount, dec!(801));
    assert_eq!(fractional.total_profit_loss, Some(dec!(5)));

    let mut loss = common::make_asset_item("9913");
    loss.shares = dec!(3);
    loss.current_price = dec!(100.5);
    loss.average_purchase_price = dec!(101);
    loss.total_purchase_amount = dec!(303);
    asset_balance::bulk_create(&pool, user, &[loss], RowLimit::new(100)).await?;
    let negative = get_json(
        &app,
        session,
        "asset-balances?include_summary=true",
        StatusCode::OK,
    )
    .await?;
    let loss_report = get_json(&app, session, "security-performance", StatusCode::OK).await?;
    let negative: shared::domain::AssetBalanceSummary =
        serde_json::from_value(negative["summary"].clone())?;
    assert_eq!(
        negative.priced_market_value - negative.priced_purchase_amount,
        dec!(-1)
    );
    assert_eq!(negative.total_profit_loss, Some(dec!(-1)));
    let loss_report: SecurityPerformanceResponse = serde_json::from_value(loss_report)?;
    assert_eq!(
        loss_report.account_rows[0].performance.holdings[0].unrealized_pnl(),
        Some(dec!(-1))
    );
    let summary: shared::domain::AssetBalanceSummary =
        serde_json::from_value(stocks["summary"].clone())?;
    assert_eq!(summary.total_market_value, dec!(805));
    assert_eq!(summary.total_profit_loss, Some(dec!(5)));
    assert_eq!(
        summary.priced_market_value - summary.priced_purchase_amount,
        dec!(5)
    );
    assert_eq!(summary.total_daily_change, dec!(80));
    let report: SecurityPerformanceResponse = serde_json::from_value(performance)?;
    let mut values = report
        .account_rows
        .iter()
        .flat_map(|r| &r.performance.holdings)
        .map(|h| h.market_value)
        .collect::<Vec<_>>();
    values.sort();
    assert_eq!(values, [Some(dec!(302)), Some(dec!(503))]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn stock_yen_rounding_matches_postgres_on_both_sides_of_zero() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let sql = format!(
        "SELECT {} FROM (SELECT $1::numeric AS shares, 1::numeric AS current_price) AS stock",
        shared::price::STOCK_MARKET_YEN_SQL
    );
    for (value, expected) in [
        (dec!(-2.5), dec!(-3)),
        (dec!(-0.5), dec!(-1)),
        (dec!(-0.49), dec!(0)),
        (dec!(0.49), dec!(0)),
        (dec!(0.5), dec!(1)),
        (dec!(2.5), dec!(3)),
    ] {
        let sql_value = db::query_scalar::<db::Numeric>(&sql, vec![Bind::from(value)])
            .fetch_one(&pool)
            .await?;
        assert_eq!(sql_value.0, expected);
        assert_eq!(shared::price::yen(value), sql_value.0);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn missing_price_excludes_valuation_and_daily_change_from_summaries() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    let mut missing = common::make_asset_item("9907");
    missing.current_price = dec!(0);
    missing.shares = dec!(200);
    missing.average_purchase_price = dec!(500);
    let stocks = [common::make_asset_item("9901"), missing];
    asset_balance::bulk_create(&pool, user, &stocks, RowLimit::new(100)).await?;
    let now = OffsetDateTime::now_utc();
    let today = (now + time::Duration::hours(9)).date();
    for (name, price, purchase, market, profit) in [
        (
            "架空投信",
            dec!(12000),
            dec!(10000),
            dec!(12000),
            dec!(2000),
        ),
        (
            "架空未公表",
            dec!(0),
            dec!(1000000),
            dec!(0),
            dec!(-1000000),
        ),
    ] {
        common::insert_fund_row(
            &pool,
            user,
            name,
            purchase,
            purchase,
            price,
            Some(dec!(10)),
            market,
            profit,
            today,
            now,
        )
        .await;
    }
    let stocks = get_json(
        &app,
        session,
        "asset-balances?include_summary=true",
        StatusCode::OK,
    )
    .await?;
    let funds = get_json(
        &app,
        session,
        "fund-balances?include_summary=true",
        StatusCode::OK,
    )
    .await?;
    let performance = get_json(&app, session, "security-performance", StatusCode::OK).await?;
    let stock: shared::domain::AssetBalanceSummary =
        serde_json::from_value(stocks["summary"].clone())?;
    assert_eq!(stock.total_purchase_amount, dec!(200000));
    assert_eq!(stock.priced_purchase_amount, dec!(100000));
    assert_eq!(stock.total_daily_change, dec!(1000));
    assert_eq!(stock.daily_change_count, Some(1));
    let fund: shared::domain::FundBalanceSummary =
        serde_json::from_value(funds["summary"].clone())?;
    assert_eq!(fund.total_market_value, dec!(12000));
    assert_eq!(fund.priced_purchase_amount, Some(dec!(10000)));
    assert_eq!(fund.total_purchase_amount, dec!(1010000));
    assert_eq!(fund.total_daily_change, dec!(10));
    assert_eq!(fund.latest_nav_count, 1);
    let report: SecurityPerformanceResponse = serde_json::from_value(performance)?;
    let holdings = report
        .account_rows
        .iter()
        .flat_map(|r| &r.performance.holdings);
    assert_eq!(
        holdings
            .filter(|h| h.unit_price.is_none() && h.market_value.is_none())
            .count(),
        2
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_period_rejects_invalid_dates() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, _, session) = common::csv_test_app(&pool).await;
    for query in [
        "year=10000",
        "year_month=2023-13",
        "date=2023-02-29",
        "date_from=bad",
        "date_to=2023-01-32",
    ] {
        get_json(
            &app,
            session,
            &format!("security-performance?{query}"),
            StatusCode::BAD_REQUEST,
        )
        .await?;
    }
    Ok(())
}

async fn seed_period(pool: &db::Db, user: UserId) -> TestResult {
    let limit = RowLimit::new(10);
    let mut gain = common::make_domestic_stock_item("9901");
    gain.trade_date = macros::date!(2022 - 12 - 29);
    gain.settlement_date = macros::date!(2023 - 01 - 04);
    gain.realized_profit_and_loss = dec!(100000);
    let mut zero = gain.clone();
    zero.trade_date = macros::date!(2023 - 01 - 05);
    zero.settlement_date = macros::date!(2023 - 01 - 10);
    zero.account = "NISA".parse()?;
    zero.realized_profit_and_loss = dec!(0);
    domestic_stock::bulk_create(pool, user, &[gain, zero], limit).await?;
    let mut asset = common::make_asset_item("9901");
    asset.account = "一般".parse()?;
    asset_balance::bulk_create(pool, user, &[asset], limit).await?;
    let mut loss = common::make_mutualfund_item("架空投信");
    loss.trade_date = macros::date!(2023 - 01 - 05);
    loss.settlement_date = macros::date!(2023 - 01 - 11);
    loss.realized_profit_and_loss = dec!(-50000);
    let mut earlier = loss.clone();
    earlier.trade_date = macros::date!(2022 - 12 - 20);
    earlier.settlement_date = macros::date!(2022 - 12 - 23);
    earlier.realized_profit_and_loss = dec!(1000);
    mutualfund::bulk_create(pool, user, &[loss, earlier], limit).await?;
    let mut receipt = common::make_dividend_item("9901");
    receipt.account = "特定・一般".parse()?;
    receipt.settlement_date = macros::date!(2023 - 01 - 06);
    let mut capital = common::make_dividend_item("");
    capital.product = "投資信託".into();
    capital.security_name = "架空投信".into();
    capital.settlement_date = macros::date!(2023 - 01 - 05);
    capital.taxes = dec!(0);
    capital.net_amount_received = dec!(1000);
    let mut old = common::make_dividend_item("9902");
    old.settlement_date = macros::date!(2021 - 12 - 01);
    let mut earlier_capital = capital.clone();
    earlier_capital.settlement_date = old.settlement_date;
    dividend::bulk_create(pool, user, &[receipt, capital, old, earlier_capital], limit).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_period_preserves_history_and_uses_settlement_year_for_tax() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    seed_period(&pool, user).await?;
    let other = common::create_test_user(&pool).await;
    dividend::bulk_create(
        &pool,
        other,
        &[common::make_dividend_item("9903")],
        RowLimit::new(1),
    )
    .await?;
    let all = get_json(&app, session, "security-performance", StatusCode::OK).await?;
    assert_eq!(
        all["available_years"],
        serde_json::json!([2023, 2022, 2021])
    );
    assert!(all["selected_year_tax"].is_null());
    for query in ["year=2023", "date_from=2023-01-01&date_to=2023-12-31"] {
        let data = get_json(
            &app,
            session,
            &format!("security-performance?{query}"),
            StatusCode::OK,
        )
        .await?;
        let mut report: SecurityPerformanceResponse = serde_json::from_value(data).unwrap();
        let tax = report.selected_year_tax.take().unwrap();
        assert_eq!(tax.year, 2023);
        assert_eq!(tax.realized_pnl, dec!(50000));
        assert_eq!(tax.dividends, dec!(999));
        let period = |account: Option<&str>| {
            report
                .account_rows
                .iter()
                .find(|r| {
                    r.performance.security_code.as_deref() == Some("9901")
                        && r.account.as_ref().map(Account::as_str) == account
                })
                .unwrap()
                .period
                .as_ref()
        };
        assert_eq!(
            period(Some("NISA")).unwrap().realized_pnl_after_tax,
            Some(dec!(0))
        );
        assert!(period(Some("特定")).is_none());
        assert!(period(Some("一般")).is_none());
        assert_eq!(period(None).unwrap().net_dividends, dec!(797));
        assert!(period(None).unwrap().realized_pnl_after_tax.is_none());
        let fund = report
            .account_rows
            .iter()
            .find(|r| r.performance.kind == SecurityKind::MutualFund)
            .unwrap()
            .period
            .as_ref()
            .unwrap();
        assert_eq!(fund.realized_pnl_after_tax, Some(dec!(-39842)));
        assert_eq!(fund.net_dividends, dec!(1000));
        assert_eq!(fund.return_of_capital, Some(dec!(1000)));
        for row in &mut report.account_rows {
            row.period = None;
        }
        assert_eq!(serde_json::to_value(report).unwrap(), all);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_period_matches_all_three_transaction_summaries() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    seed_period(&pool, user).await?;
    for query in [
        "year=2022",
        "year=2023",
        "year_month=2023-1",
        "date=2023-01-05",
        "date_from=2022-12-29&date_to=2023-01-05",
        "date_to=2021-12-01",
        "date_from=2023-01-06",
    ] {
        let data = get_json(
            &app,
            session,
            &format!("security-performance?{query}"),
            StatusCode::OK,
        )
        .await?;
        let rows = data["account_rows"].as_array().unwrap();
        for (path, kind, field, total) in [
            (
                "domestic-stock-transactions",
                Some("domestic_stock"),
                "realized_pnl_after_tax",
                "total_realized_profit_and_loss_after_tax",
            ),
            (
                "mutual-fund-transactions",
                Some("mutual_fund"),
                "realized_pnl_after_tax",
                "total_realized_profit_and_loss_after_tax",
            ),
            (
                "dividends",
                None,
                "net_dividends",
                "total_net_amount_received",
            ),
        ] {
            let detail = get_json(
                &app,
                session,
                &format!("{path}?{query}&include_summary=true"),
                StatusCode::OK,
            )
            .await?;
            let sum: Decimal = rows
                .iter()
                .filter(|r| kind.is_none_or(|k| r["kind"] == k))
                .filter_map(|row| {
                    serde_json::from_value::<Option<Decimal>>(row["period"][field].clone()).unwrap()
                })
                .sum();
            assert_eq!(
                sum,
                serde_json::from_value::<Decimal>(detail["summary"][total].clone()).unwrap(),
                "{path}?{query}"
            );
        }
        assert_eq!(
            data["selected_year_tax"].is_object(),
            query.starts_with("year=")
        );
    }
    Ok(())
}

async fn import_fund(pool: &db::Db, user: UserId, date: &str) -> Result<(), ApiError> {
    use backend::services::{csv::pipeline::CsvImport, fund_balance::FundBalanceDomain};
    let csv = format!(
        "投資信託種別,口座区分,ファンド,保有数量[口],平均取得価額[円],取得総額[円],基準価額[円],時価評価額[円],評価損益[円],基準価額基準日\n\
         投資信託,特定,架空投信,1000000,9500,950000,9500,950000,0,{date}"
    );
    FundBalanceDomain::upload_csv(pool, user, csv.as_bytes(), RowLimit::new(10)).await?;
    Ok(())
}

const PREVIOUS: &str = "架空　投信Ａ";
const CURRENT: &str = "架空成長投信(青空)";
const SIMILAR: &str = "架空　投信Ａ別コース";

async fn seed_renamed_fund(pool: &db::Db, user: UserId) -> TestResult {
    let limit = RowLimit::new(10);
    let mut sales = Vec::new();
    let mut receipts = Vec::new();
    for (name, account, year, amount) in [
        (PREVIOUS, "特定", 2024, dec!(100)),
        (CURRENT, "特定", 2025, dec!(200)),
        (PREVIOUS, "NISA", 2024, dec!(400)),
        (SIMILAR, "特定", 2025, dec!(800)),
    ] {
        let mut receipt = common::make_dividend_item("");
        receipt.product = "投資信託".into();
        receipt.security_name = name.into();
        receipt.account = account.parse()?;
        receipt.settlement_date = Date::from_calendar_date(year, Month::March, 25)?;
        receipt.dividends_before_tax = amount;
        receipt.net_amount_received = amount;
        receipt.taxes = Decimal::ZERO;
        let mut sale = common::make_mutualfund_item(name);
        sale.account = account.parse()?;
        sale.trade_date = receipt.settlement_date;
        sale.settlement_date = receipt.settlement_date;
        sale.cancellation_amount_yen = amount * dec!(10);
        sale.realized_profit_and_loss = amount;
        sales.push(sale);
        receipts.push(receipt);
    }
    dividend::bulk_create(pool, user, &receipts, limit).await?;
    mutualfund::bulk_create(pool, user, &sales, limit).await?;
    for (name, market) in [
        (PREVIOUS, dec!(11000)),
        (CURRENT, dec!(12000)),
        (SIMILAR, dec!(13000)),
    ] {
        common::insert_fund_row(
            pool,
            user,
            name,
            dec!(10000),
            dec!(10000),
            market,
            None,
            market,
            market - dec!(10000),
            macros::date!(2025 - 04 - 01),
            OffsetDateTime::now_utc(),
        )
        .await;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn renamed_fund_combines_holdings_distributions_and_sales_by_account() -> TestResult {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    seed_renamed_fund(&pool, user).await?;
    db::query("DELETE FROM fund_aliases", vec![])
        .execute(&pool)
        .await?;
    let separate = security_performance::list(&pool, user).await?;
    assert_eq!(separate.account_rows.len(), 4);

    for registered in [false, true] {
        if registered {
            db::query(
                "INSERT INTO fund_aliases (alias_key, current_name, source_url)
                 VALUES (fund_name_normalize('架空投信a'), $1, 'https://example.com/fund')",
                vec![Bind::from(CURRENT)],
            )
            .execute(&pool)
            .await?;
            let mut tx = pool.begin_with_user(user).await?;
            let name = db::query_scalar::<String>(
                "SELECT current_name FROM fund_aliases WHERE current_user = 'app_restricted'",
                vec![],
            )
            .fetch_one(&mut tx)
            .await?;
            assert_eq!(name, CURRENT);
            tx.rollback().await?;
        }
        for (path, field, expected) in [
            ("fund-balances", "fund_name", 3),
            ("dividends", "security_name", 4),
            ("mutual-fund-transactions", "fund_name", 4),
        ] {
            let json = get_json(&app, session, path, StatusCode::OK).await?;
            let rows = json["data"].as_array().ok_or("一覧なし")?;
            assert_eq!(rows.len(), expected, "{path}");
            assert!(rows.iter().any(|row| row[field] == PREVIOUS));
            assert!(rows.iter().any(|row| row[field] == SIMILAR));
            for row in rows {
                let mapped = registered && row[field] == PREVIOUS;
                assert_eq!(
                    row["current_fund_name"].as_str(),
                    mapped.then_some(CURRENT),
                    "{path}"
                );
            }
        }
    }

    let json = get_json(
        &app,
        session,
        "security-performance?year=2024",
        StatusCode::OK,
    )
    .await?;
    let report: SecurityPerformanceResponse = serde_json::from_value(json)?;
    assert_eq!(report.account_rows.len(), 3);
    let mut totals = [Decimal::ZERO; 4];
    for row in &report.account_rows {
        let fund = &row.performance;
        assert_eq!(fund.kind, SecurityKind::MutualFund);
        let (amount, market, period) = match (
            fund.security_name.as_str(),
            row.account.as_ref().map(Account::as_str),
        ) {
            (CURRENT, Some("特定")) => {
                (dec!(300), dec!(23000), Some((dec!(100), Some(dec!(80)))))
            }
            (CURRENT, Some("NISA")) => (dec!(400), dec!(0), Some((dec!(400), Some(dec!(400))))),
            (SIMILAR, Some("特定")) => (dec!(800), dec!(13000), None),
            key => panic!("想定外の銘柄・口座 {key:?}"),
        };
        assert_eq!(fund.holdings.len(), usize::from(!market.is_zero()));
        let values = [
            fund.holdings.iter().filter_map(|h| h.market_value).sum(),
            fund.net_dividends,
            fund.gross_sales.ok_or("解約額なし")?,
            fund.realized_pnl,
        ];
        assert_eq!(values, [market, amount, amount * dec!(10), amount]);
        assert_eq!(
            row.period
                .as_ref()
                .map(|p| (p.net_dividends, p.realized_pnl_after_tax)),
            period
        );
        for (total, value) in totals.iter_mut().zip(values) {
            *total += value;
        }
    }
    assert_eq!(totals, [dec!(36000), dec!(1500), dec!(15000), dec!(1500)]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_return_of_capital_is_not_profit_held_or_sold() {
    let (pool, _node) = common::start_test_pool().await;
    for sold in [false, true] {
        let user = common::create_test_user(&pool).await;
        let mut receipt = common::make_dividend_item("");
        receipt.product = "投資信託".into();
        receipt.security_name = "架空投信".into();
        receipt.dividends_before_tax = dec!(50000);
        receipt.taxes = dec!(0);
        receipt.net_amount_received = dec!(50000);
        dividend::bulk_create(&pool, user, &[receipt], RowLimit::new(10))
            .await
            .unwrap();
        if sold {
            let mut sale = common::make_mutualfund_item("架空投信");
            sale.trade_date = macros::date!(2024 - 04 - 02);
            sale.settlement_date = macros::date!(2024 - 04 - 05);
            sale.cancellation_amount_yen = dec!(950000);
            sale.realized_profit_and_loss = dec!(0);
            mutualfund::bulk_create(&pool, user, &[sale], RowLimit::new(10))
                .await
                .unwrap();
        } else {
            import_fund(&pool, user, "").await.unwrap();
        }
        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(data.account_rows.len(), 1);
        let fund = &data.account_rows[0].performance;
        assert_eq!(fund.net_dividends, dec!(50000));
        assert_eq!(fund.return_of_capital, Some(dec!(50000)));
        assert_eq!(fund.realized_pnl, dec!(0));
        if sold {
            assert_eq!(fund.gross_sales, Some(dec!(950000)));
            assert_eq!(fund.holdings, [] as [Holding; 0]);
        } else {
            assert_eq!(fund.gross_sales, None);
            assert_eq!(fund.holdings[0].purchase_amount, dec!(950000));
            assert_eq!(fund.holdings[0].unrealized_pnl(), Some(dec!(0)));
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn fund_distributions_use_the_same_ordinary_amount_for_capital_and_refunds() {
    let (pool, _node) = common::start_test_pool().await;
    let today = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    let limit = RowLimit::new(10);
    for (account, gross, tax, ordinary) in [
        ("特定", dec!(10000), dec!(1015), Some(dec!(4996))),
        ("特定", dec!(10000), dec!(1625), Some(dec!(7999))),
        ("特定", dec!(10000), dec!(1970), Some(dec!(9697))),
        ("特定", dec!(10000), dec!(0), Some(dec!(0))),
        ("NISA", dec!(10000), dec!(0), None),
        ("特定", dec!(5), dec!(0), Some(dec!(0))),
        ("特定", dec!(10000), dec!(2030), Some(dec!(10000))),
        ("特定", dec!(10000), dec!(2031), Some(dec!(10000))),
    ] {
        let user = common::create_test_user(&pool).await;
        let mut receipt = common::make_dividend_item("");
        receipt.product = "投資信託".into();
        receipt.security_name = "架空投信".into();
        receipt.account = account.parse().unwrap();
        receipt.settlement_date = today;
        receipt.dividends_before_tax = gross;
        receipt.taxes = tax;
        receipt.net_amount_received = gross - tax;
        dividend::bulk_create(&pool, user, &[receipt], limit)
            .await
            .unwrap();

        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(data.account_rows.len(), 1);
        let row = &data.account_rows[0];
        assert_eq!(row.account.as_ref().map(Account::as_str), Some(account));
        let fund = &row.performance;
        assert_eq!(
            data.current_year_taxable_dividends,
            ordinary.unwrap_or_default(),
            "{account} {tax}"
        );
        assert_eq!(fund.return_of_capital, ordinary.map(|o| gross - o));
        assert_eq!(fund.net_dividends, gross - tax);
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn uncertain_distributions_keep_cash_and_market_but_not_a_guessed_profit() {
    let (pool, _node) = common::start_test_pool().await;
    let today = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    for (account, gross, tax, net) in [
        ("NISA成長投資枠", dec!(50000), dec!(0), dec!(50000)),
        ("特定", dec!(10000), dec!(812), dec!(9187)),
        ("特定", dec!(10000), dec!(2032), dec!(7968)),
    ] {
        let user = common::create_test_user(&pool).await;
        import_fund(&pool, user, "").await.unwrap();
        let mut ordinary = common::make_dividend_item("");
        ordinary.product = "投資信託".into();
        ordinary.security_name = "架空投信".into();
        ordinary.settlement_date =
            Date::from_calendar_date(today.year(), Month::January, 1).unwrap();
        let mut uncertain = ordinary.clone();
        uncertain.settlement_date += time::Duration::DAY;
        uncertain.account = account.parse().unwrap();
        uncertain.dividends_before_tax = gross;
        uncertain.taxes = tax;
        uncertain.net_amount_received = net;
        dividend::bulk_create(&pool, user, &[ordinary, uncertain], RowLimit::new(10))
            .await
            .unwrap();
        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(data.current_year_taxable_dividends, dec!(1000));
        let rows = &data.account_rows;
        assert_eq!(
            rows.iter()
                .map(|r| r.performance.net_dividends)
                .sum::<Decimal>(),
            dec!(797) + net
        );
        let uncertain = rows
            .iter()
            .find(|r| r.account.as_ref().map(Account::as_str) == Some(account))
            .unwrap();
        assert_eq!(uncertain.performance.return_of_capital, None);
        let held = rows
            .iter()
            .find(|r| !r.performance.holdings.is_empty())
            .unwrap();
        assert_eq!(
            held.performance.holdings[0].market_value,
            Some(dec!(950000))
        );
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn sale_uses_the_account_and_balance_day_even_when_imports_are_out_of_order() {
    use backend::services::{asset_balance::AssetBalanceDomain, csv::pipeline::CsvImport};
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let mut sale = common::make_domestic_stock_item("9901");
    sale.account = "特定口座".parse().unwrap();
    sale.shares = dec!(50);
    sale.proceeds = dec!(60000);
    sale.realized_profit_and_loss = dec!(10000);
    domestic_stock::bulk_create(&pool, user, &[sale], limit)
        .await
        .unwrap();
    for (day, shares, value) in [
        ("2024/03/19", 100, None),
        ("2024/03/20", 50, Some(dec!(60000))),
        ("2024/03/21", 100, Some(dec!(120000))),
    ] {
        let csv = format!(
            "■特定口座\n銘柄コード,銘柄名,保有数量[株],平均取得価額[円],取得総額[円],現在値[円],時価評価額[円],保有基準日\n\
             9901,架空商事,{shares},1000,{cost},1200,{market},{day}\n\
             ■NISA口座\n9901,架空商事,10,1000,10000,1200,12000,2024/03/19",
            cost = shares * 1000,
            market = shares * 1200,
        );
        AssetBalanceDomain::upload_csv(&pool, user, csv.as_bytes(), limit)
            .await
            .unwrap();
        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(data.account_rows.len(), 2);
        let nisa = &data.account_rows[0].performance;
        let specific = &data.account_rows[1].performance;
        assert_eq!(nisa.holdings[0].market_value, Some(dec!(12000)));
        assert_eq!(nisa.gross_sales, None);
        assert_eq!(specific.gross_sales, Some(dec!(60000)));
        assert_eq!(specific.realized_pnl, dec!(10000));
        let holding = &specific.holdings[0];
        assert_eq!(holding.market_value, value, "{day}");
        assert_eq!(holding.is_stale, value.is_none());
        assert_eq!(holding.purchase_amount, Decimal::from(shares * 1000));
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_sale_after_balance_invalidates_only_that_holding() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let mut asset = common::make_asset_item("9901");
    asset.current_price = dec!(1200);
    asset_balance::bulk_create(
        &pool,
        user,
        &[asset, common::make_asset_item("9902")],
        limit,
    )
    .await
    .unwrap();
    db::query(
        "UPDATE asset_balances SET created_at = '2024-03-19 19:00+09' WHERE user_id = $1",
        vec![Bind::from(user)],
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut sale = common::make_domestic_stock_item("9901");
    sale.proceeds = dec!(120000);
    sale.realized_profit_and_loss = dec!(20000);
    domestic_stock::bulk_create(&pool, user, &[sale], limit)
        .await
        .unwrap();
    let data = security_performance::list(&pool, user).await.unwrap();
    let outdated = &data.account_rows[0].performance.holdings[0];
    assert!(outdated.is_stale);
    assert_eq!((outdated.market_value, outdated.unit_price), (None, None));
    assert_eq!(
        data.account_rows[1].performance.holdings[0].unrealized_pnl(),
        Some(dec!(10000))
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn performance_csv_price_date_is_never_inferred_from_upload() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let mut dates = vec![];
    for date in ["2024/03/18", ""] {
        import_fund(&pool, user, date).await.unwrap();
        let data = security_performance::list(&pool, user).await.unwrap();
        dates.push(
            data.account_rows[0].performance.holdings[0]
                .price_as_of
                .clone(),
        );
    }
    assert_eq!(dates, [Some("2024-03-18".into()), None]);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn netting_follows_settlement_across_tabs_before_search() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let mut stock = common::make_domestic_stock_item("9901");
    stock.proceeds = dec!(300000);
    stock.realized_profit_and_loss = dec!(100000);
    let mut fund = common::make_mutualfund_item("架空投信甲");
    fund.trade_date = stock.trade_date - time::Duration::DAY;
    fund.settlement_date = stock.settlement_date + time::Duration::DAY;
    fund.account = "特定口座".parse().unwrap();
    fund.realized_profit_and_loss = dec!(-100000);
    domestic_stock::bulk_create(&pool, user, &[stock], limit)
        .await
        .unwrap();
    mutualfund::bulk_create(&pool, user, &[fund], limit)
        .await
        .unwrap();
    let data = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(data.account_rows.len(), 2);
    assert_eq!(data.account_rows[0].performance.sale_taxes, dec!(20315));
    let refund = data.account_rows[1].performance.sale_taxes;
    assert_eq!(refund, dec!(-20315));
    let mut other = common::make_mutualfund_item("架空投信乙");
    other.settlement_date += time::Duration::days(2);
    other.realized_profit_and_loss = dec!(100000);
    mutualfund::bulk_create(&pool, user, &[other], limit)
        .await
        .unwrap();
    let mut loss = common::make_domestic_stock_item("9902");
    loss.settlement_date += time::Duration::days(3);
    loss.realized_profit_and_loss = dec!(-100000);
    domestic_stock::bulk_create(&pool, user, &[loss], limit)
        .await
        .unwrap();
    let stocks = search::search::<domestic_stock::DomesticStockDomain>(
        &pool,
        user,
        DomesticStockSearchQueryParams {
            security_code: Some("9902".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(stocks.data[0].taxes, refund);
    let mut params = MutualfundSearchQueryParams::default();
    params.search.include_summary = Some(true);
    let all = search::search::<mutualfund::MutualfundDomain>(&pool, user, params.clone())
        .await
        .unwrap();
    assert_eq!(
        all.data
            .iter()
            .find(|r| r.fund_name == "架空投信甲")
            .unwrap()
            .taxes,
        refund
    );
    params.search.q = Some("甲".into());
    let filtered = search::search::<mutualfund::MutualfundDomain>(&pool, user, params)
        .await
        .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.data[0].taxes, refund);
    assert_eq!(filtered.summary.unwrap().total_taxes, refund);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn netting_general_sales_are_separate_from_specific_and_exempt_sales() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let today = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    let mut loss = common::make_domestic_stock_item("9901");
    loss.settlement_date = today;
    loss.realized_profit_and_loss = dec!(-100000);
    let mut gain = common::make_domestic_stock_item("9902");
    gain.settlement_date = today;
    gain.account = "一般".parse().unwrap();
    let mut exempt = gain.clone();
    exempt.account = "NISA".parse().unwrap();
    let mut fund = common::make_mutualfund_item("架空投信");
    fund.settlement_date = today;
    fund.account = "一般口座".parse().unwrap();
    fund.realized_profit_and_loss = dec!(-5000);
    domestic_stock::bulk_create(&pool, user, &[loss, gain, exempt], limit)
        .await
        .unwrap();
    mutualfund::bulk_create(&pool, user, &[fund], limit)
        .await
        .unwrap();
    let data = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(data.current_year_taxable_realized_pnl, dec!(-100000));
    let taxes: Vec<_> = data
        .account_rows
        .iter()
        .map(|row| {
            (
                row.account.as_ref().map(Account::as_str),
                row.performance.sale_taxes,
            )
        })
        .collect();
    assert_eq!(
        taxes,
        [
            (Some("特定"), dec!(0)),
            (Some("NISA"), dec!(0)),
            (Some("一般"), dec!(2031)),
            (Some("一般"), dec!(-1016)),
        ]
    );
    let params = DomesticStockSearchQueryParams {
        account: Some("一般".into()),
        ..Default::default()
    };
    let rows = search::search::<domestic_stock::DomesticStockDomain>(&pool, user, params)
        .await
        .unwrap();
    assert_eq!(rows.data[0].realized_profit_and_loss_after_tax, dec!(7969));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn netting_dividend_refund_cannot_exceed_domestic_withholding() {
    let (pool, _node) = common::start_test_pool().await;
    let today = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    let loss = Holding {
        account: "特定".parse().unwrap(),
        shares: dec!(100),
        purchase_amount: dec!(100000),
        is_stale: false,
        unit_price: None,
        market_value: Some(dec!(80000)),
        price_as_of: None,
    };
    for (product, account, withheld, refund) in [
        ("投資信託", "特定・一般", dec!(812), dec!(811)),
        ("投資信託", "特定", dec!(0), dec!(0)),
        ("外国株式", "NISA", dec!(1000), dec!(0)),
        ("外国株式", "特定", dec!(2828), dec!(0)),
        ("国内株式", "旧NISA", dec!(2031), dec!(0)),
        ("国内株式", "特定", dec!(1000), dec!(0)),
        ("国内株式", "特定", dec!(2531), dec!(0)),
        ("国内株式", "特定・一般", dec!(2031), dec!(2030)),
    ] {
        let user = common::create_test_user(&pool).await;
        let mut item = common::make_dividend_item("9901");
        item.settlement_date = today;
        item.product = product.into();
        item.account = account.parse().unwrap();
        item.dividends_before_tax = dec!(10000);
        item.taxes = withheld;
        item.net_amount_received = item.dividends_before_tax - withheld;
        dividend::bulk_create(&pool, user, &[item], RowLimit::new(10))
            .await
            .unwrap();
        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(
            data.current_year_tax_change(
                &format!("{}-06-01", today.year()),
                false,
                [(SecurityKind::DomesticStock, &loss)],
            ),
            Some(-refund),
            "{product} {account} {withheld}"
        );
        if product != "外国株式" {
            assert_eq!(
                data.account_rows[0].performance.net_dividends,
                dec!(10000) - withheld
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn next_year_totals_include_only_taxable_sales_and_receipts_settled_next_year() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let year = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .year();
    let december = Date::from_calendar_date(year, Month::December, 29).unwrap();
    let january = Date::from_calendar_date(year + 1, Month::January, 5).unwrap();
    let mut sale = common::make_domestic_stock_item("9901");
    sale.trade_date = december;
    sale.settlement_date = january;
    sale.realized_profit_and_loss = dec!(300);
    let mut exempt = sale.clone();
    exempt.account = "NISA".parse().unwrap();
    domestic_stock::bulk_create(&pool, user, &[sale, exempt], limit)
        .await
        .unwrap();
    let mut receipt = common::make_dividend_item("9901");
    receipt.settlement_date = january;
    let mut untaxed = receipt.clone();
    untaxed.account = "NISA".parse().unwrap();
    untaxed.taxes = dec!(0);
    untaxed.net_amount_received = untaxed.dividends_before_tax;
    dividend::bulk_create(&pool, user, &[receipt, untaxed], limit)
        .await
        .unwrap();

    let data = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(data.current_year_taxable_realized_pnl, dec!(0));
    assert_eq!(data.current_year_taxable_dividends, dec!(0));
    assert_eq!(data.next_year_taxable_realized_pnl, Some(dec!(300)));
    assert_eq!(data.next_year_taxable_dividends, Some(dec!(999)));
    assert_eq!(
        data.settlement_tax(&december.to_string(), true)
            .unwrap()
            .dividends,
        dec!(999)
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn api_aggregates_sales_and_receipts_by_account_and_settlement_year() {
    let (pool, _node) = common::start_test_pool().await;
    let (app, user, session) = common::csv_test_app(&pool).await;
    let other = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let year = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .year();
    let previous = Date::from_calendar_date(year - 1, Month::December, 29).unwrap();
    let january = Date::from_calendar_date(year, Month::January, 5).unwrap();

    let mut gain = common::make_domestic_stock_item("9901");
    gain.trade_date = previous;
    gain.settlement_date = january;
    gain.proceeds = dec!(300000);
    gain.realized_profit_and_loss = dec!(100000);
    let mut loss = common::make_domestic_stock_item("9902");
    loss.trade_date = january;
    loss.settlement_date = january + time::Duration::days(2);
    loss.realized_profit_and_loss = dec!(-90000);
    let mut nisa = loss.clone();
    nisa.account = "NISA".parse().unwrap();
    nisa.realized_profit_and_loss = dec!(1000);
    nisa.security_name = "銘柄_9902旧".into();
    domestic_stock::bulk_create(&pool, other, &[gain.clone()], limit)
        .await
        .unwrap();
    domestic_stock::bulk_create(&pool, user, &[gain, loss, nisa], limit)
        .await
        .unwrap();

    let mut fund = common::make_mutualfund_item("架空 投信Ａ");
    fund.trade_date = previous;
    fund.settlement_date = january;
    fund.realized_profit_and_loss = dec!(10000);
    let mut old = fund.clone();
    old.fund_name = "架空投信A（愛称）".into();
    old.settlement_date = previous;
    old.realized_profit_and_loss = dec!(-50000);
    mutualfund::bulk_create(&pool, user, &[fund, old], limit)
        .await
        .unwrap();

    let mut stock = common::make_dividend_item("9901");
    stock.settlement_date = january;
    let mut exempt = stock.clone();
    exempt.account = "NISA".parse().unwrap();
    exempt.taxes = dec!(0);
    exempt.net_amount_received = dec!(1000);
    exempt.security_name = "旧社名".into();
    exempt.settlement_date = previous;
    let mut distribution = common::make_dividend_item("");
    distribution.product = "投資信託".into();
    distribution.security_name = "架空投信a".into();
    distribution.settlement_date = january;
    let mut older = stock.clone();
    older.settlement_date = previous - time::Duration::days(10);
    dividend::bulk_create(&pool, other, &[stock.clone()], limit)
        .await
        .unwrap();
    dividend::bulk_create(&pool, user, &[stock, exempt, distribution, older], limit)
        .await
        .unwrap();

    let response = app
        .oneshot(
            Request::get("/api/v1/security-performance")
                .header("cookie", format!("__Host-session_token={session}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = body::to_bytes(response.into_body(), 100_000).await.unwrap();
    let data: SecurityPerformanceResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(data.current_year_taxable_realized_pnl, dec!(20000));
    assert_eq!(data.current_year_taxable_dividends, dec!(1999));
    assert_sales_and_receipts(&data);
}

fn assert_sales_and_receipts(data: &SecurityPerformanceResponse) {
    let expected = [
        ("NISA", Some("9901"), "銘柄_9901", 1000, None, 0, 0),
        (
            "特定",
            Some("9901"),
            "銘柄_9901",
            1594,
            Some(300_000),
            100_000,
            20315,
        ),
        ("NISA", Some("9902"), "銘柄_9902", 0, Some(100_000), 1000, 0),
        (
            "特定",
            Some("9902"),
            "銘柄_9902",
            0,
            Some(100_000),
            -90000,
            -18283,
        ),
        (
            "特定",
            None,
            "架空投信A（愛称）",
            0,
            Some(12_000_000),
            -50000,
            0,
        ),
        (
            "特定",
            None,
            "架空投信a",
            797,
            Some(12_000_000),
            10000,
            2031,
        ),
    ];
    assert_eq!(data.account_rows.len(), expected.len());
    for (row, (account, code, name, net, sales, pnl, taxes)) in
        data.account_rows.iter().zip(expected)
    {
        let p = &row.performance;
        assert_eq!(row.account.as_ref().map(Account::as_str), Some(account));
        assert_eq!(
            p.kind,
            if code.is_some() {
                SecurityKind::DomesticStock
            } else {
                SecurityKind::MutualFund
            }
        );
        assert_eq!(p.security_code.as_deref(), code);
        assert_eq!(p.security_name, name);
        assert_eq!(p.net_dividends, Decimal::from(net));
        assert_eq!(p.return_of_capital, Some(dec!(0)));
        assert_eq!(p.gross_sales, sales.map(Decimal::from));
        assert_eq!(p.realized_pnl, Decimal::from(pnl));
        assert_eq!(p.sale_taxes, Decimal::from(taxes));
        assert_eq!(p.holdings, [] as [Holding; 0]);
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn combined_dividends_join_the_only_taxable_account_or_stay_unassigned() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(20);
    let asset = |code: &str, account: &str| {
        let mut item = common::make_asset_item(code);
        item.account = account.parse().unwrap();
        item
    };
    asset_balance::bulk_create(
        &pool,
        user,
        &[
            asset("9901", "特定"),
            asset("9901", "NISA成長投資枠"),
            asset("9902", "一般"),
            asset("9903", "特定"),
            asset("9904", "旧NISA"),
        ],
        limit,
    )
    .await
    .unwrap();
    let sales =
        [("9901", "特定口座"), ("9903", "一般"), ("9905", "特定")].map(|(code, account)| {
            let mut sale = common::make_domestic_stock_item(code);
            sale.account = account.parse().unwrap();
            sale
        });
    domestic_stock::bulk_create(&pool, user, &sales, limit)
        .await
        .unwrap();
    let receipts = ["9901", "9902", "9903", "9904", "9905", "9906"].map(|code| {
        let mut item = common::make_dividend_item(code);
        item.account = "特定・一般".parse().unwrap();
        item
    });
    let mut exempt = common::make_dividend_item("9901");
    exempt.account = "NISA成長投資枠".parse().unwrap();
    exempt.taxes = dec!(0);
    exempt.net_amount_received = dec!(1000);
    dividend::bulk_create(
        &pool,
        user,
        &[receipts.as_slice(), &[exempt]].concat(),
        limit,
    )
    .await
    .unwrap();

    let data = security_performance::list(&pool, user).await.unwrap();
    let rows: Vec<_> = data
        .account_rows
        .iter()
        .map(|row| {
            (
                row.performance.security_code.as_deref().unwrap(),
                row.performance.security_name.as_str(),
                row.account.as_ref().map(Account::as_str),
                row.performance.net_dividends,
                row.performance.holdings.len(),
            )
        })
        .collect();
    let expected = [
        (
            "9901",
            "テスト銘柄9901",
            Some("NISA成長投資枠"),
            dec!(1000),
            1,
        ),
        ("9901", "テスト銘柄9901", Some("特定"), dec!(797), 1),
        ("9902", "テスト銘柄9902", Some("一般"), dec!(797), 1),
        ("9903", "テスト銘柄9903", Some("一般"), dec!(0), 0),
        ("9903", "テスト銘柄9903", Some("特定"), dec!(0), 1),
        ("9903", "テスト銘柄9903", None, dec!(797), 0),
        ("9904", "テスト銘柄9904", Some("旧NISA"), dec!(0), 1),
        ("9904", "テスト銘柄9904", None, dec!(797), 0),
        ("9905", "銘柄_9905", Some("特定"), dec!(797), 0),
        ("9906", "銘柄_9906", None, dec!(797), 0),
    ];
    assert_eq!(rows, expected);
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn return_of_capital_stays_in_the_account_that_received_it() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    import_fund(&pool, user, "").await.unwrap();
    let receipt = |account: &str| {
        let mut item = common::make_dividend_item("");
        item.product = "投資信託".into();
        item.security_name = "架空投信".into();
        item.account = account.parse().unwrap();
        item.dividends_before_tax = dec!(10000);
        item.taxes = dec!(0);
        item.net_amount_received = dec!(10000);
        item
    };
    dividend::bulk_create(
        &pool,
        user,
        &[receipt("特定"), receipt("NISA成長投資枠")],
        RowLimit::new(10),
    )
    .await
    .unwrap();
    let data = security_performance::list(&pool, user).await.unwrap();
    let rows: Vec<_> = data
        .account_rows
        .iter()
        .map(|row| {
            (
                row.account.as_ref().map(Account::as_str),
                row.performance.net_dividends,
                row.performance.return_of_capital,
                row.performance.holdings.len(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (Some("NISA成長投資枠"), dec!(10000), None, 0),
            (Some("特定"), dec!(10000), Some(dec!(10000)), 1),
        ]
    );
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn domestic_dividends_without_codes_are_grouped_by_name() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let receipt = |name: &str, date, amount| {
        let mut item = common::make_dividend_item("");
        item.security_name = name.into();
        item.settlement_date = date;
        item.unit_price = amount;
        item.shares = dec!(1);
        item.dividends_before_tax = amount;
        item.taxes = dec!(0);
        item.net_amount_received = amount;
        item
    };
    let first = [
        receipt("架空甲", macros::date!(2025 - 01 - 01), dec!(8)),
        receipt("架空乙", macros::date!(2025 - 01 - 02), dec!(16)),
    ];
    let extra = [receipt("架空甲", macros::date!(2025 - 01 - 03), dec!(4))];
    for (items, expected_a, total) in [
        (first.as_slice(), dec!(8), dec!(24)),
        (extra.as_slice(), dec!(12), dec!(28)),
    ] {
        dividend::bulk_create(&pool, user, items, limit)
            .await
            .unwrap();
        let rows = security_performance::list(&pool, user)
            .await
            .unwrap()
            .account_rows;
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(
            rows.iter()
                .map(|s| s.performance.net_dividends)
                .sum::<Decimal>(),
            total
        );
        for (name, expected) in [("架空甲", expected_a), ("架空乙", dec!(16))] {
            let row = rows
                .iter()
                .map(|r| &r.performance)
                .find(|s| s.security_name == name)
                .unwrap();
            assert_eq!(row.kind, SecurityKind::DomesticStock);
            assert_eq!(row.security_code.as_deref(), Some(""));
            assert_eq!(row.net_dividends, expected);
        }
    }
}

async fn users_with_reversed_trade_ids(
    pool: &db::Db,
    loss_code: &str,
    loss_fund: &str,
) -> Result<[UserId; 2], ApiError> {
    let date = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    let limit = RowLimit::new(10);
    let trades = [
        ("9901", "架空投信A", dec!(10000)),
        (loss_code, loss_fund, dec!(-10000)),
    ];
    let stocks = trades.map(|(code, _, pnl)| {
        let mut item = common::make_domestic_stock_item(code);
        item.trade_date = date;
        item.settlement_date = date;
        item.realized_profit_and_loss = pnl;
        item
    });
    let funds = trades.map(|(_, name, pnl)| {
        let mut item = common::make_mutualfund_item(name);
        item.trade_date = date;
        item.settlement_date = date;
        item.realized_profit_and_loss = pnl;
        item
    });

    let first = common::create_test_user(pool).await;
    let second = common::create_test_user(pool).await;
    for (user, gain_id, loss_id) in [(first, 1, 2), (second, 4, 3)] {
        domestic_stock::bulk_create(pool, user, &stocks, limit).await?;
        mutualfund::bulk_create(pool, user, &funds, limit).await?;
        for table in ["domestic_stocks", "mutualfunds"] {
            db::query(
                format!(
                    "UPDATE {table} SET id = CASE WHEN realized_profit_and_loss > 0
                         THEN $2 ELSE $3 END WHERE user_id = $1"
                ),
                vec![
                    Bind::from(user),
                    Bind::from(Uuid::from_u128(gain_id)),
                    Bind::from(Uuid::from_u128(loss_id)),
                ],
            )
            .execute(pool)
            .await?;
        }
    }
    Ok([first, second])
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn same_day_sales_keep_their_net_pnl_when_ids_are_reversed() {
    let (pool, _node) = common::start_test_pool().await;
    let users = users_with_reversed_trade_ids(&pool, "9902", "架空投信B")
        .await
        .unwrap();
    for user in users {
        let data = security_performance::list(&pool, user).await.unwrap();
        assert_eq!(data.current_year_tax(), dec!(0));
        assert_eq!(data.account_rows.len(), 4);
        for (code, name, expected) in [
            ("9901", "架空投信A", dec!(7969)),
            ("9902", "架空投信B", dec!(-7969)),
        ] {
            let stock = data
                .account_rows
                .iter()
                .map(|row| &row.performance)
                .find(|s| s.security_code.as_deref() == Some(code))
                .unwrap();
            let fund = data
                .account_rows
                .iter()
                .map(|row| &row.performance)
                .find(|s| s.security_name == name)
                .unwrap();
            let stock_rows = search::search::<domestic_stock::DomesticStockDomain>(
                &pool,
                user,
                DomesticStockSearchQueryParams {
                    security_code: Some(code.into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let fund_rows = search::search::<mutualfund::MutualfundDomain>(
                &pool,
                user,
                MutualfundSearchQueryParams {
                    fund_name: Some(name.into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            assert_eq!(stock_rows.total, 1);
            assert_eq!(fund_rows.total, 1);
            assert_eq!(
                [
                    stock.realized_pnl - stock.sale_taxes,
                    fund.realized_pnl - fund.sale_taxes,
                    stock_rows.data[0].realized_profit_and_loss_after_tax,
                    fund_rows.data[0].realized_profit_and_loss_after_tax,
                ],
                [expected; 4]
            );
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn same_day_sales_of_one_security_use_pnl_before_id() {
    let (pool, _node) = common::start_test_pool().await;
    let users = users_with_reversed_trade_ids(&pool, "9901", "架空投信A")
        .await
        .unwrap();
    for user in users {
        let stocks = search::search::<domestic_stock::DomesticStockDomain>(
            &pool,
            user,
            DomesticStockSearchQueryParams::default(),
        )
        .await
        .unwrap();
        let funds = search::search::<mutualfund::MutualfundDomain>(
            &pool,
            user,
            MutualfundSearchQueryParams::default(),
        )
        .await
        .unwrap();
        assert_eq!(stocks.data.len(), 2);
        assert_eq!(funds.data.len(), 2);
        for row in stocks.data {
            assert_eq!(row.taxes, dec!(0));
        }
        for row in funds.data {
            assert_eq!(row.taxes, dec!(0));
        }
    }
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn balances_use_adjusted_shares_keep_missing_prices_and_isolate_users() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let other = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let asset = common::make_asset_item("9901");
    asset_balance::bulk_create(
        &pool,
        other,
        &[asset.clone(), common::make_asset_item("9903")],
        limit,
    )
    .await
    .unwrap();
    let empty = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(empty.account_rows, [] as [AccountPerformance; 0]);
    assert_eq!(empty.current_year_tax(), dec!(0));

    let mut missing = asset.clone();
    missing.account = "NISA".parse().unwrap();
    missing.current_price = dec!(0);
    asset_balance::bulk_create(
        &pool,
        user,
        &[
            asset,
            missing,
            common::make_asset_item("9902"),
            common::make_asset_item("9904"),
        ],
        limit,
    )
    .await
    .unwrap();
    db::query(
        "UPDATE asset_balances SET created_at = '2025-01-01' WHERE user_id = $1",
        vec![Bind::from(user)],
    )
    .execute(&pool)
    .await
    .unwrap();
    db::query(
        "INSERT INTO security_prices (security_code, current_price, price_as_of,
          split_date, split_numerator, split_denominator)
         VALUES ('9902', 650.25, '2025-03-01', '2025-02-10', 2, 1),
                ('9904', 2500, '2025-03-01', '2025-02-10', 1, 2)",
        vec![],
    )
    .execute(&pool)
    .await
    .unwrap();

    let data = security_performance::list(&pool, user).await.unwrap();
    let rows = &data.account_rows;
    assert_eq!(rows.len(), 4);
    let missing = &rows[0].performance.holdings[0];
    assert_eq!(missing.account.as_str(), "NISA");
    assert_eq!(missing.market_value, None);
    assert_eq!(missing.unit_price, None);
    assert_eq!(missing.unrealized_pnl(), None);
    assert_eq!(missing.purchase_amount, dec!(100000));
    let held = &rows[1].performance.holdings[0];
    assert_eq!(held.account.as_str(), "特定");
    assert_eq!(held.unrealized_pnl(), Some(dec!(10000)));
    assert_eq!(held.market_value, Some(dec!(110000)));
    assert_eq!(held.unit_price, Some(dec!(1100)));
    assert_eq!(held.price_as_of, None);
    let split = &rows[2].performance;
    assert_eq!(split.holdings[0].shares, dec!(200));
    assert_eq!(split.holdings[0].market_value, Some(dec!(130050)));
    assert_eq!(split.holdings[0].unit_price, Some(dec!(650.25)));
    assert_eq!(split.holdings[0].unrealized_pnl(), Some(dec!(30050)));
    assert_eq!(split.holdings[0].price_as_of.as_deref(), Some("2025-03-01"));
    assert_eq!(split.gross_sales, None);
    assert_eq!(split.net_dividends, dec!(0));
    let merged = &rows[3].performance.holdings[0];
    assert_eq!(merged.shares, dec!(50));
    assert_eq!(merged.market_value, Some(dec!(125000)));
    assert_eq!(merged.unrealized_pnl(), Some(dec!(25000)));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn normalized_fund_holdings_share_one_account_without_multiplying_receipts() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let mut receipt = common::make_dividend_item("");
    receipt.product = "投資信託".into();
    receipt.security_name = "架空投信a".into();
    dividend::bulk_create(&pool, user, &[receipt], RowLimit::new(10))
        .await
        .unwrap();
    for name in ["架空　投信Ａ", "架空投信A"] {
        common::insert_fund_row(
            &pool,
            user,
            name,
            dec!(10000),
            dec!(10000),
            dec!(12000),
            None,
            dec!(12000),
            dec!(2000),
            macros::date!(2025 - 03 - 01),
            OffsetDateTime::now_utc(),
        )
        .await;
    }
    let data = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(data.account_rows.len(), 1);
    let fund = &data.account_rows[0].performance;
    assert_eq!(fund.holdings.len(), 1);
    assert_eq!(fund.net_dividends, dec!(797));
    assert_eq!(fund.holdings[0].shares, dec!(20000));
    assert_eq!(fund.holdings[0].market_value, Some(dec!(24000)));
    assert_eq!(fund.holdings[0].unrealized_pnl(), Some(dec!(4000)));
    assert_eq!(fund.holdings[0].price_as_of.as_deref(), Some("2025-03-01"));
    assert_eq!(fund.holdings[0].purchase_amount, dec!(20000));

    db::query(
        "UPDATE fund_balances SET base_price = 0 WHERE user_id = $1 AND fund_name = '架空投信A'",
        vec![Bind::from(user)],
    )
    .execute(&pool)
    .await
    .unwrap();
    let data = security_performance::list(&pool, user).await.unwrap();
    let holding = &data.account_rows[0].performance.holdings[0];
    assert_eq!(holding.unrealized_pnl(), None);
    assert_eq!(holding.market_value, None);
    assert_eq!(holding.unit_price, None);
    assert_eq!(holding.purchase_amount, dec!(20000));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn fund_market_value_and_pnl_follow_the_same_updated_price() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let today = OffsetDateTime::now_utc()
        .to_offset(macros::offset!(+9))
        .date();
    let name = "架空成長投信";
    common::insert_fund_row(
        &pool,
        user,
        name,
        dec!(15000),
        dec!(15000),
        dec!(10000),
        None,
        dec!(15000),
        dec!(0),
        today,
        OffsetDateTime::now_utc(),
    )
    .await;
    db::query(
        "INSERT INTO fund_codes SELECT fund_name_normalize($1), '90000001', $1",
        vec![Bind::from(name)],
    )
    .execute(&pool)
    .await
    .unwrap();
    common::put_fund_price(&pool, "90000001", "11001", "1", today).await;

    let data = security_performance::list(&pool, user).await.unwrap();
    let holding = &data.account_rows[0].performance.holdings[0];
    assert_eq!(holding.price_as_of, Some(today.to_string()));
    assert_eq!(holding.market_value, Some(dec!(16501)));
    assert_eq!(holding.unit_price, Some(dec!(11001)));
    assert_eq!(holding.unrealized_pnl(), Some(dec!(1501)));
}

#[tokio::test]
#[ignore = "requires Docker to run Postgres container"]
async fn partial_sale_and_dividend_only_keep_distinct_purchase_amounts() {
    let (pool, _node) = common::start_test_pool().await;
    let user = common::create_test_user(&pool).await;
    let limit = RowLimit::new(10);
    let mut sale = common::make_domestic_stock_item("9901");
    sale.account = "NISA".parse().unwrap();
    sale.proceeds = dec!(55000);
    sale.realized_profit_and_loss = dec!(5000);
    domestic_stock::bulk_create(&pool, user, &[sale], limit)
        .await
        .unwrap();
    asset_balance::bulk_create(&pool, user, &[common::make_asset_item("9901")], limit)
        .await
        .unwrap();
    dividend::bulk_create(&pool, user, &[common::make_dividend_item("9902")], limit)
        .await
        .unwrap();

    let data = security_performance::list(&pool, user).await.unwrap();
    assert_eq!(data.account_rows.len(), 3);
    let sold = &data.account_rows[0].performance;
    assert_eq!(sold.gross_sales, Some(dec!(55000)));
    assert_eq!(sold.realized_pnl, dec!(5000));
    assert_eq!(sold.sale_taxes, dec!(0));
    assert_eq!(sold.holdings, [] as [Holding; 0]);
    let held = &data.account_rows[1].performance;
    assert_eq!(held.gross_sales, None);
    assert_eq!(held.holdings[0].purchase_amount, dec!(100000));
    assert_eq!(held.holdings[0].unrealized_pnl(), Some(dec!(10000)));
    let receipt = &data.account_rows[2].performance;
    assert_eq!(receipt.gross_sales, None);
    assert_eq!(receipt.holdings, [] as [Holding; 0]);
    assert_eq!(receipt.net_dividends, dec!(797));
}
