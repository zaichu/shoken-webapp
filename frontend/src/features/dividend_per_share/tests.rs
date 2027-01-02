use super::*;
use crate::testing;

#[test]
fn fund_receipts_add_to_stocks_by_settlement_date() {
    let row = |code, product, date, gross| {
        serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001", "product": product,
            "security_code": code, "security_name": "架空銘柄", "account": "特定",
            "settlement_date": date, "unit_price": 0, "shares": 1,
            "dividends_before_tax": gross, "taxes": 0, "net_amount_received": gross,
            "created_at": "2026-11-28T00:00:00Z"
        }))
        .unwrap()
    };
    let rows = [
        row("9901", "投資信託", "2025-11-28", 100),
        row("9901", "投資信託", "2026-11-28", 200),
        row("9902", "投資信託", "2026-10-10", 400),
        row("9901", "投資信託", "2025-11-27", 800),
        row("9901", "投資信託", "2026-11-29", 800),
        row("9903", "国内株式", "2026-11-28", 800),
    ];
    let distributions = super::fund_distributions(&rows, "2025-11-28", "2026-11-28");
    assert_eq!(distributions.total, 700.into());
    assert_eq!(
        super::combine_annual_forecast(Some(1_000.0), Some(distributions.total)),
        Some(1_700.0)
    );
    assert_eq!(
        super::combine_annual_forecast(None, Some(distributions.total)),
        Some(700.0)
    );
    assert_eq!(
        combine_annual_forecast(Some(1_000.0), Some(Decimal::ZERO)),
        Some(1_000.0)
    );
    assert_eq!(
        combine_annual_forecast(None, Some(Decimal::ZERO)),
        Some(0.0)
    );
    assert_eq!(combine_annual_forecast(None, None), None);
}

#[test]
fn fund_distributions_match_holdings_by_normalized_name() {
    let row = |name: &str, product: &str, date: &str, gross: i32| {
        serde_json::from_value::<Dividend>(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001", "product": product,
            "security_code": "", "security_name": name, "account": "特定・一般",
            "settlement_date": date, "unit_price": 0, "shares": 1,
            "dividends_before_tax": gross, "taxes": 0, "net_amount_received": gross,
            "created_at": "2026-11-28T00:00:00Z"
        }))
        .unwrap()
    };
    let rows = [
        Dividend {
            current_fund_name: Some("架空ファンドＡ".into()),
            ..row("架空旧投信", "投資信託", "2026-06-15", 5000)
        },
        Dividend {
            account: " ＮＩＳＡ口座 ".parse().unwrap(),
            ..row("架空ファンドA", "投資信託", "2026-06-15", 2000)
        },
        Dividend {
            account: " ".parse().unwrap(),
            ..row("架空ファンドA", "投資信託", "2026-06-15", 300)
        },
        row("架空ファンドA", "投資信託", "2025-11-29", 9000),
        row("架空ファンドB", "投資信託", "2026-09-15", 2000),
        row("架空ファンドB", "国内株式", "2026-09-15", 2000),
    ];
    let maps = DividendMaps {
        fund_distributions: super::fund_distributions(&rows, "2025-11-30", "2026-11-30"),
        ..DividendMaps::default()
    };
    assert_eq!(maps.fund_distributions.total, 9300.into());
    assert_eq!(maps.fund_distributions.by_account.len(), 3);
    let amount = |name, account| super::fund_distribution_for(name, account, &maps);
    assert_eq!(amount("架空ファンドA", "特定"), Some(5000.0));
    assert_eq!(amount("架空ファンドA", "特定口座"), Some(5000.0));
    assert_eq!(amount("架空ファンドA", "NISA"), Some(2000.0));
    assert_eq!(amount("架空ファンドA", "NISA成長投資枠"), Some(2000.0));
    assert_eq!(amount("架空ファンドA", "NISAつみたて投資枠"), Some(2000.0));
    assert_eq!(amount("架空ファンドA", "旧NISA"), None);
    assert_eq!(amount("架空ファンドA", "一般"), Some(5000.0));
    assert_eq!(amount("架空ファンドA", " "), None);
    assert_eq!(amount("架空ファンドB", "特定"), Some(2000.0));
    assert_eq!(amount("架空ファンドB", "NISA"), None);
    assert_eq!(amount("架空ファンドC", "特定"), None);
}

#[test]
fn fund_distributions_keep_detailed_receipts_within_their_account() {
    let mut maps = DividendMaps::default();
    for (account, amount) in [("NISA", 100), ("NISA成長投資枠", 200), ("特定", 400)] {
        let key = super::fund_distribution_key("架空ファンド", account).unwrap();
        maps.fund_distributions
            .by_account
            .insert(key, amount.into());
    }
    let amount = |account| super::fund_distribution_for("架空ファンド", account, &maps);
    assert_eq!(amount("NISA成長"), Some(300.0));
    assert_eq!(amount("NISAつみたて投資枠"), Some(100.0));
    assert_eq!(amount("NISA"), Some(100.0));
    assert_eq!(amount("特定"), Some(400.0));
    assert_eq!(amount("一般"), None);
}

#[test]
fn pending_max_retries_saturates_for_huge_holdings() {
    assert_eq!(super::dividend_pending_max_retries(usize::MAX), u32::MAX);
}

#[test]
fn dividend_poll_budget_stops_when_settled_or_exhausted() {
    let mut budget = DividendPollBudget::new(1);
    assert!(budget.finish_batch(false));
    let mut budget = DividendPollBudget::new(1);
    for _ in 0..dividend_pending_max_retries(1) {
        assert!(!budget.finish_batch(true));
    }
    assert!(budget.finish_batch(true));
}

#[test]
fn poll_does_not_retry_api_client_errors() {
    for error in [ApiError::http(400), ApiError::http(500), ApiError::Timeout] {
        let result = testing::block_on(super::poll_dividends_with(
            &["9904".to_owned()],
            || true,
            |_| panic!(),
            std::future::ready(Ok(FundDistributions::default())),
            || std::future::ready(Err(error.clone())),
            || -> std::future::Ready<()> { panic!("API の失敗を再試行した") },
        ))
        .unwrap()
        .unwrap();
        assert!(result.failed);
        assert!(!result.stock_received);
    }
}

#[test]
fn poll_reports_failure_if_still_pending_at_the_limit() {
    let mut waits = 0;
    let result = testing::block_on(super::poll_dividends_with(
        &["9904".to_owned()],
        || true,
        |_| {},
        std::future::ready(Ok(FundDistributions::default())),
        || {
            std::future::ready(Ok(DividendBatchResponse {
                items: vec![self::estimate("9904", None, "pending")],
            }))
        },
        || {
            waits += 1;
            assert!(waits <= super::dividend_pending_max_retries(1));
            std::future::ready(())
        },
    ))
    .unwrap()
    .unwrap();
    assert_eq!(waits, super::dividend_pending_max_retries(1));
    assert!(result.failed);
}

#[test]
fn poll_starts_stocks_while_fund_is_pending_and_publishes_together() {
    let codes = ["9904".to_owned()];
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let stock_started = std::cell::Cell::new(false);
    let fund_ready = std::cell::Cell::new(false);
    let mut poll = std::pin::pin!(super::poll_dividends_with(
        &codes,
        || true,
        |maps| {
            assert!(fund_ready.get());
            assert_eq!(maps.fund_distributions.total, Decimal::from(200));
        },
        std::future::poll_fn(|_| {
            if fund_ready.get() {
                std::task::Poll::Ready(Ok(FundDistributions {
                    total: 200.into(),
                    ..FundDistributions::default()
                }))
            } else {
                std::task::Poll::Pending
            }
        }),
        || async {
            assert!(!stock_started.replace(true));
            Ok(DividendBatchResponse::default())
        },
        || std::future::ready(()),
    ));
    assert!(poll.as_mut().poll(&mut cx).is_pending());
    assert!(stock_started.get());
    fund_ready.set(true);
    let result = testing::block_on(poll).unwrap().unwrap();
    assert!(result.stock_received);
    assert!(!result.failed);
}

#[test]
fn poll_stops_on_stock_unauthorized_even_while_fund_is_pending() {
    let result = testing::block_on(super::poll_dividends_with(
        &["9904".to_owned()],
        || true,
        |_| panic!(),
        std::future::pending(),
        || std::future::ready(Err(ApiError::http(401))),
        || std::future::ready(()),
    ));
    assert!(matches!(result, Err(error) if error.is_unauthorized()));
}

#[test]
fn poll_discards_unauthorized_response_after_logout() {
    let current = std::cell::Cell::new(true);
    let result = testing::block_on(super::poll_dividends_with(
        &["9904".to_owned()],
        || current.get(),
        |_| panic!(),
        std::future::ready(Ok(FundDistributions::default())),
        || async {
            current.set(false);
            Err(ApiError::http(401))
        },
        || std::future::ready(()),
    ));
    assert!(matches!(result, Ok(None)));
}

#[test]
fn poll_without_stocks_only_fetches_fund_distributions() {
    let result = testing::block_on(super::poll_dividends_with(
        &[],
        || true,
        |_| panic!(),
        std::future::ready(Ok(FundDistributions {
            total: 200.into(),
            ..FundDistributions::default()
        })),
        || async { panic!() },
        || std::future::ready(()),
    ))
    .unwrap()
    .unwrap();
    assert!(!result.stock_received);
    assert!(!result.failed);
    assert_eq!(result.fund_distributions.total, Decimal::from(200));
}

#[test]
fn poll_publishes_stocks_and_marks_failure_when_fund_fetch_fails() {
    let result = testing::block_on(super::poll_dividends_with(
        &["9904".to_owned()],
        || true,
        |maps| {
            assert_eq!(maps.per_share.get("9904"), Some(&50.0));
        },
        std::future::ready(Err(ApiError::Network)),
        || {
            std::future::ready(Ok(DividendBatchResponse {
                items: vec![self::estimate("9904", Some(50.0), "ok")],
            }))
        },
        || std::future::ready(()),
    ))
    .unwrap()
    .unwrap();
    assert!(result.stock_received);
    assert!(result.failed);
}

#[test]
fn poll_keeps_a_partial_stock_response_on_network_error() {
    let codes = ["9904".to_owned()];
    let mut requests = 0;
    let mut waits = 0;
    let mut published = Vec::new();
    let result = testing::block_on(poll_dividends_with(
        &codes,
        || true,
        |maps| {
            published.push(maps);
        },
        std::future::ready(Ok(FundDistributions {
            total: 200.into(),
            ..FundDistributions::default()
        })),
        || {
            requests += 1;
            std::future::ready(if requests == 1 {
                Ok(serde_json::from_value(serde_json::json!({
                    "items": [{"security_code": "9904", "status": "pending"}]
                }))
                .unwrap())
            } else {
                Err(ApiError::Network)
            })
        },
        || {
            waits += 1;
            std::future::ready(())
        },
    ))
    .unwrap()
    .unwrap();
    assert_eq!(requests, 2);
    assert_eq!(waits, 1);
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].fund_distributions.total, 200.into());
    assert!(result.stock_received);
    assert!(result.failed);
}

#[test]
fn poll_stops_on_an_unauthorized_stock_response() {
    let result = testing::block_on(poll_dividends_with(
        &["9904".to_owned()],
        || true,
        |_| panic!("an unauthorized response must not publish estimates"),
        std::future::ready(Ok(FundDistributions::default())),
        || std::future::ready(Err(ApiError::http(401))),
        || -> std::future::Ready<()> { panic!("an unauthorized response must not retry") },
    ));
    assert!(matches!(result, Err(error) if error.is_unauthorized()));
}

#[test]
fn fetch_dividend_batch_uses_shared_request_without_changing_wire_codes() {
    let codes = vec![
        "9904".to_string(),
        "9904".to_string(),
        String::new(),
        "9904-1".to_string(),
    ];
    let result = testing::block_on(fetch_dividend_batch(
        &codes,
        |request: shared::dividend_per_share::DividendPerShareBatchRequest| {
            assert_eq!(
                serde_json::to_value(request).unwrap(),
                serde_json::json!({"security_codes":codes})
            );
            std::future::ready(Ok(DividendBatchResponse { items: vec![] }))
        },
    ));
    assert!(result.unwrap().items.is_empty());
}

#[test]
fn dividend_response_projection_keeps_partial_and_unknown_status_compatibility() {
    for value in [
        serde_json::json!({}),
        serde_json::json!({"items":[{"security_code":"9904","status":"ok","dividend_per_share":50}]}),
        serde_json::json!({"items":[{"security_code":"9904","status":"future","dividend_per_share":50,"is_stale":false}]}),
        serde_json::json!({"items":[{"security_code":"9904","dividend_per_share":50,"is_stale":false}]}),
    ] {
        assert!(serde_json::from_value::<DividendBatchResponse>(value.clone()).is_ok());
        assert!(
            serde_json::from_value::<shared::dividend_per_share::DividendPerShareBatchResponse>(
                value
            )
            .is_err()
        );
    }
}

#[test]
fn unique_sorted_codes_dedupes() {
    assert_eq!(
        unique_sorted_codes(&["9914".to_string(), "9904".to_string(), "9914".to_string()]),
        vec!["9904".to_string(), "9914".to_string()]
    );
    assert_eq!(unique_sorted_codes(&[]), [] as [String; 0]);
}

#[test]
fn sorted_codes_collects_unique_sorted_security_codes() {
    let row = |code: &str| {
        serde_json::from_value::<AssetBalance>(serde_json::json!({
            "id": format!("stock-{code}"),
            "security_code": code,
            "security_name": "架空銘柄",
            "shares": 100,
            "average_purchase_price": 100,
            "total_purchase_amount": 10000,
            "current_price": 120,
            "daily_change": 0,
            "price_as_of": "2026-10-17",
            "prev_close": 120,
            "created_at": ""
        }))
        .unwrap()
    };
    let rows = vec![row("9914"), row("9904"), row("9914")];
    assert_eq!(
        sorted_codes(&rows),
        vec!["9904".to_string(), "9914".to_string()]
    );
    assert_eq!(sorted_codes(&[]), Vec::<String>::new());
}

#[test]
fn portfolio_kpi_with_forecast_combines_stocks_and_funds() {
    let holdings = vec![
        KpiHolding {
            security_code: "9904".to_string(),
            shares: 100.0,
            total_purchase_amount: 10_000.0,
        },
        KpiHolding {
            security_code: "9914".to_string(),
            shares: 200.0,
            total_purchase_amount: 40_000.0,
        },
    ];
    let mut maps = DividendMaps::default();
    maps.per_share.insert("9904".to_string(), 50.0);
    assert_eq!(
        super::portfolio_kpi_with_forecast(&holdings, &[], &maps).total_annual_dividends,
        Some(5_000.0)
    );
    let funds = [crate::testing::asset_balance::fund_row("100", "10", None)];
    for (name, account, amount) in [
        ("ファンド100", "特定", 7000),
        ("ファンド100", "NISA", 1000),
        ("ファンド200", "特定", 2000),
    ] {
        let key = super::fund_distribution_key(name, account).unwrap();
        maps.fund_distributions
            .by_account
            .insert(key, amount.into());
    }
    let kpi = super::portfolio_kpi_with_forecast(&holdings, &funds, &maps);
    assert_eq!(kpi.total_annual_dividends, Some(12_000.0));
    assert_eq!(
        super::portfolio_kpi_with_forecast(&[], &funds, &maps).total_annual_dividends,
        Some(7_000.0)
    );
    assert!(
        super::portfolio_kpi_with_forecast(&holdings, &funds, &DividendMaps::default())
            .total_annual_dividends
            .is_none()
    );
}

#[test]
fn pending_budget_covers_initial_cron_delay_and_four_codes_per_minute() {
    for (count, minutes) in [(1, 2), (4, 2), (5, 3), (40, 11), (100, 26), (101, 27)] {
        let retries = super::dividend_pending_max_retries(count);
        assert_eq!(retries * super::DIVIDEND_RETRY_DELAY_MS, minutes * 60_000);
    }
}

#[test]
fn fetch_dividend_batch_splits_at_one_hundred_and_merges_responses() {
    let mut codes: Vec<_> = (9900..=9999).map(|n| n.to_string()).collect();
    codes.push("990A".to_owned());
    let mut sizes = Vec::new();
    let result = testing::block_on(super::fetch_dividend_batch(&codes, |request| {
        sizes.push(request.security_codes.len());
        let items = request
            .security_codes
            .iter()
            .map(|code| self::estimate(code.as_str(), Some(50.0), "ok"))
            .collect();
        std::future::ready(Ok(DividendBatchResponse { items }))
    }))
    .unwrap();
    assert_eq!(sizes, [100, 1]);
    assert_eq!(
        result
            .items
            .into_iter()
            .map(|item| item.security_code)
            .collect::<Vec<_>>(),
        codes
    );
}

#[test]
fn batch_keeps_last_known_dividend_after_error() {
    let batch = DividendBatchResponse {
        items: vec![
            self::estimate("9904", Some(50.0), "error"),
            self::estimate("9905", Some(0.0), "error"),
            self::estimate("9906", None, "error"),
        ],
    };
    let (maps, _) = super::dividend_maps_from_batch(&batch);
    assert_eq!(maps.per_share.get("9904"), Some(&50.0));
    assert_eq!(maps.per_share.get("9905"), Some(&0.0));
    assert!(!maps.per_share.contains_key("9906"));
}

fn estimate(code: &str, per_share: Option<f64>, status: &str) -> DividendEstimateItem {
    DividendEstimateItem {
        security_code: code.to_string(),
        dividend_per_share: per_share,
        interim_dividend_per_share: None,
        final_dividend_per_share: None,
        status: Some(status.to_string()),
    }
}

#[test]
fn yield_includes_zero_but_excludes_unknown_purchase_amounts() {
    let holdings = ["9901", "9902", "9903"].map(|code| KpiHolding {
        security_code: code.into(),
        shares: 200.0,
        total_purchase_amount: 240_000.0,
    });
    let (maps, pending) = dividend_maps_from_batch(&DividendBatchResponse {
        items: vec![
            estimate("9901", Some(60.0), "ok"),
            estimate("9902", Some(0.0), "zero"),
            estimate("9903", None, "unknown"),
        ],
    });
    assert!(!pending);
    let kpi = portfolio_kpi_with_forecast(&holdings, &[], &maps);
    assert_eq!(kpi.total_purchase_amount, 720_000.0);
    assert_eq!(kpi.total_annual_dividends, Some(12_000.0));
    assert_eq!(kpi.dividend_yield, Some(2.5));
}

#[test]
fn dividend_batch_maps_match_hook() {
    let batch = DividendBatchResponse {
        items: vec![
            estimate("9904", Some(50.0), "ok"),
            estimate("9914", Some(0.0), "ok"),
            estimate("0001", None, "pending"),
            estimate("0002", None, "error"),
            estimate("0003", Some(10.0), "zero"),
            estimate("0004", None, "ok"),
        ],
    };
    let (maps, has_pending) = dividend_maps_from_batch(&batch);
    assert!(has_pending);
    assert!(maps.responded);
    assert_eq!(maps.per_share.get("9904"), Some(&50.0));
    assert!(!maps.per_share.contains_key("9914"));
    assert_eq!(maps.per_share.get("0003"), Some(&0.0));
    assert!(!maps.per_share.contains_key("0004"));
    assert_eq!(maps.status.get("0001").map(String::as_str), Some("pending"));
    assert_eq!(maps.status.get("0002").map(String::as_str), Some("error"));
    assert_eq!(maps.status.get("0003").map(String::as_str), Some("zero"));

    let settled = DividendBatchResponse {
        items: vec![estimate("9904", Some(50.0), "ok")],
    };
    let (_, settled_pending) = dividend_maps_from_batch(&settled);
    assert!(!settled_pending);
    let (_, empty_pending) = dividend_maps_from_batch(&DividendBatchResponse { items: vec![] });
    assert!(!empty_pending);
}

#[test]
fn dividend_batch_maps_keep_split_including_zero() {
    let batch = DividendBatchResponse {
        items: vec![DividendEstimateItem {
            security_code: "9904".to_string(),
            dividend_per_share: Some(100.0),
            interim_dividend_per_share: Some(0.0),
            final_dividend_per_share: Some(100.0),
            status: Some("ok".to_string()),
        }],
    };
    let (maps, _) = dividend_maps_from_batch(&batch);
    assert_eq!(maps.interim_per_share.get("9904"), Some(&0.0));
    assert_eq!(maps.final_per_share.get("9904"), Some(&100.0));

    let missing = DividendBatchResponse {
        items: vec![estimate("9914", Some(50.0), "ok")],
    };
    let (maps, _) = dividend_maps_from_batch(&missing);
    assert!(!maps.interim_per_share.contains_key("9914"));
    assert!(!maps.final_per_share.contains_key("9914"));
}
#[test]
fn fetch_dividend_batch_forwards_codes_and_returns_response() {
    let captured = std::cell::RefCell::new(Vec::new());
    let codes = vec!["9914".to_string(), "9904".to_string(), "9914".to_string()];
    let result = testing::block_on(fetch_dividend_batch(&codes, |request| {
        *captured.borrow_mut() = request
            .security_codes
            .into_iter()
            .map(String::from)
            .collect();
        std::future::ready(Ok(DividendBatchResponse {
            items: vec![estimate("9904", Some(50.0), "ok")],
        }))
    }));

    assert_eq!(*captured.borrow(), codes);
    let response = result.expect("モック応答をそのまま返すはず");
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].security_code, "9904");
    assert_eq!(response.items[0].dividend_per_share, Some(50.0));
}

#[test]
fn fetch_dividend_batch_propagates_http_error() {
    let result = testing::block_on(fetch_dividend_batch(&["9904".to_string()], |_request| {
        std::future::ready(Err(ApiError::Parse))
    }));
    assert_eq!(result.unwrap_err(), ApiError::Parse);
}

proptest::proptest! {
    #[test]
    fn prop_unique_sorted_codes_matches_set(
        codes in proptest::collection::vec("[0-9A-Za-z]{0,8}", 0..32usize),
    ) {
        let expected: Vec<String> = codes
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        proptest::prop_assert_eq!(unique_sorted_codes(&codes), expected);
    }

    #[test]
    fn prop_pending_max_retries_monotone(count in 0usize..10_000) {
        let retries = super::dividend_pending_max_retries(count);
        proptest::prop_assert!(
            retries <= super::dividend_pending_max_retries(count.saturating_add(1))
        );
    }

    #[test]
    fn prop_maps_from_batch_matches_naive(
        items in proptest::collection::vec(
            (
                "[0-9]{4}",
                proptest::option::of(-100.0f64..1000.0f64),
                proptest::sample::select(vec!["ok", "pending", "error", "zero"]),
            ),
            0..16usize
        ),
    ) {
        let items: Vec<DividendEstimateItem> = items
            .into_iter()
            .map(|(code, per_share, status)| DividendEstimateItem {
                security_code: code.clone(),
                dividend_per_share: per_share,
                interim_dividend_per_share: None,
                final_dividend_per_share: None,
                status: Some(status.to_string()),
            })
            .collect();
        let batch = DividendBatchResponse { items: items.clone() };
        let (maps, has_pending) = dividend_maps_from_batch(&batch);

        let mut expected_per_share = HashMap::new();
        let mut expected_status = HashMap::new();
        let mut expected_pending = false;
        for item in &items {
            if let Some(status) = &item.status {
                expected_status.insert(item.security_code.clone(), status.clone());
                if status == "pending" {
                    expected_pending = true;
                }
                if status == "zero" {
                    expected_per_share.insert(item.security_code.clone(), 0.0);
                } else if let Some(per_share) = item.dividend_per_share
                    && ((status == "ok" && per_share > 0.0) || (status == "error" && per_share >= 0.0))
                {
                    expected_per_share
                        .insert(item.security_code.clone(), per_share);
                }
            }
        }
        proptest::prop_assert_eq!(maps.per_share, expected_per_share);
        proptest::prop_assert_eq!(maps.status, expected_status);
        proptest::prop_assert_eq!(has_pending, expected_pending);
    }
}
