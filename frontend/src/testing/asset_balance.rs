use crate::api::dto::{
    AssetBalance, AssetBalanceListResponse, AssetBalanceSummary, FundBalance, SessionUser,
};
use crate::features::asset_balance::{
    AssetBalanceCsvStore, AssetBalanceLookupStore, BalanceSlot, DataOps, FundSlot,
};
use crate::features::dividend_per_share::DividendMaps;
use crate::session::SessionStore;
use crate::support::pagination;
use leptos::prelude::*;
use rust_decimal::Decimal;

pub(crate) fn user(id: &str) -> SessionUser {
    SessionUser {
        id: id.to_string(),
        email: format!("{id}@example.com"),
        name: None,
        picture_url: None,
    }
}

pub(crate) fn balance_row(id: usize) -> AssetBalance {
    AssetBalance {
        id: format!("id-{id}").into(),
        security_code: format!("{id:04}").parse().unwrap(),
        security_name: "銘柄".to_string(),
        account: None,
        shares: rust_decimal_macros::dec!(100),
        average_purchase_price: rust_decimal_macros::dec!(2500),
        total_purchase_amount: rust_decimal_macros::dec!(250000),
        current_price: rust_decimal_macros::dec!(2600),
        daily_change: rust_decimal_macros::dec!(50),
        price_as_of: Some("2024-01-16".to_string()),
        prev_close: Some(rust_decimal_macros::dec!(2550)),
        created_at: String::new(),
    }
}

pub(crate) fn fund_row(market: &str, profit: &str, day_change: Option<i64>) -> FundBalance {
    serde_json::from_value(serde_json::json!({
        "id": format!("fund-{market}-{profit}"),
        "fund_name": format!("ファンド{market}"),
        "dividends_course": null,
        "account": "特定",
        "shares": 10000,
        "average_purchase_price": 10000,
        "total_purchase_amount": 1000,
        "base_price": 11000,
        "base_price_day_change": day_change,
        "base_price_month_change": null,
        "market_value": market.parse::<rust_decimal::Decimal>().unwrap(),
        "profit_loss": profit.parse::<rust_decimal::Decimal>().unwrap(),
        "profit_loss_rate": null,
        "total_return": null,
        "price_as_of": "2026-10-10",
        "price_source": "csv",
        "nav_is_latest": true,
        "expected_nav_date": null,
        "created_at": "2026-10-17T00:00:00Z"
    }))
    .unwrap()
}

pub(crate) fn balance_page(
    range: std::ops::Range<usize>,
    total: i64,
    summary_total: Option<Decimal>,
) -> AssetBalanceListResponse {
    AssetBalanceListResponse {
        data: range.map(balance_row).collect(),
        total,
        page: 1,
        per_page: i64::try_from(pagination::LIST_PER_PAGE).unwrap_or(i64::MAX),
        summary: summary_total.map(|total_purchase_amount| AssetBalanceSummary {
            total_market_value: rust_decimal_macros::dec!(0),
            total_purchase_amount,
            total_daily_change: rust_decimal_macros::dec!(0),
            priced_market_value: rust_decimal_macros::dec!(0),
            priced_purchase_amount: total_purchase_amount,
            has_missing_daily_change: false,
        }),
        facets: None,
    }
}

pub(crate) fn csv_store(
    session: &SessionStore,
    balances: RwSignal<BalanceSlot>,
    dividends: RwSignal<DividendMaps>,
) -> AssetBalanceCsvStore {
    AssetBalanceCsvStore::new(
        *session,
        balances,
        RwSignal::<FundSlot>::new(None),
        dividends,
        RwSignal::new(AssetBalanceLookupStore::new()),
        RwSignal::new(DataOps::default()),
    )
}

#[cfg(test)]
mod tests;
