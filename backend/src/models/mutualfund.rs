use crate::models::common;
use crate::models::common::{SearchParamsAccessor, SearchQueryParams};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::value::Account;
use time::Date;
use utoipa::ToSchema;
use validator::{Validate, ValidationErrors};

pub use shared::domain::{Mutualfund, MutualfundSummary};

pub(crate) const MAX_DIVIDENDS_CHARS: usize = 100;

impl crate::db::FromRow for Mutualfund {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            id: row.try_get("id")?,
            user_id: row.try_get("user_id")?,
            trade_date: row.try_get("trade_date")?,
            settlement_date: row.try_get("settlement_date")?,
            fund_name: row.try_get("fund_name")?,
            current_fund_name: row.try_get("current_fund_name")?,
            dividends: row.try_get("dividends")?,
            account: row.try_get("account")?,
            shares: row.try_get::<_, crate::db::Numeric>("shares")?.0,
            exchange_rate: row.try_get::<_, crate::db::Numeric>("exchange_rate")?.0,
            cancellation_unit_price_yen: row
                .try_get::<_, crate::db::Numeric>("cancellation_unit_price_yen")?
                .0,
            cancellation_amount_yen: row
                .try_get::<_, crate::db::Numeric>("cancellation_amount_yen")?
                .0,
            average_acquisition_price_yen: row
                .try_get::<_, crate::db::Numeric>("average_acquisition_price_yen")?
                .0,
            realized_profit_and_loss: row
                .try_get::<_, crate::db::Numeric>("realized_profit_and_loss")?
                .0,
            taxes: row.try_get::<_, crate::db::Numeric>("taxes")?.0,
            realized_profit_and_loss_after_tax: row
                .try_get::<_, crate::db::Numeric>("realized_profit_and_loss_after_tax")?
                .0,
            created_at: row.try_get("created_at")?,
        })
    }
}

impl crate::db::FromRow for MutualfundSummary {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            total_realized_profit_and_loss: row
                .try_get::<_, crate::db::Numeric>("total_realized_profit_and_loss")?
                .0,
            total_taxes: row.try_get::<_, crate::db::Numeric>("total_taxes")?.0,
            total_realized_profit_and_loss_after_tax: row
                .try_get::<_, crate::db::Numeric>("total_realized_profit_and_loss_after_tax")?
                .0,
        })
    }
}

/// 投資信託作成リクエスト
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateMutualfundRequest {
    #[serde(with = "crate::models::date_serde")]
    pub trade_date: Date,
    #[serde(with = "crate::models::date_serde")]
    pub settlement_date: Date,
    pub fund_name: String,
    pub dividends: Option<String>,
    #[schema(value_type = String)]
    pub account: Account,
    #[schema(value_type = f64)]
    pub shares: Decimal,
    #[schema(value_type = f64)]
    pub exchange_rate: Decimal,
    #[schema(value_type = f64)]
    pub cancellation_unit_price_yen: Decimal,
    #[schema(value_type = f64)]
    pub cancellation_amount_yen: Decimal,
    #[schema(value_type = f64)]
    pub average_acquisition_price_yen: Decimal,
    #[schema(value_type = f64)]
    pub realized_profit_and_loss: Decimal,
    #[schema(value_type = f64)]
    pub taxes: Decimal,
    #[schema(value_type = f64)]
    pub realized_profit_and_loss_after_tax: Decimal,
}

/// 投資信託一覧の検索クエリパラメータ（共通 `SearchQueryParams` + 投資信託固有の絞り込み）
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct MutualfundSearchQueryParams {
    #[serde(flatten)]
    pub search: SearchQueryParams,
    /// 口座での絞り込み
    pub account: Option<String>,
    /// ファンド名での絞り込み
    pub fund_name: Option<String>,
    /// 分配金での絞り込み
    pub dividends: Option<String>,
}

impl SearchParamsAccessor for MutualfundSearchQueryParams {
    fn search_params(&self) -> &SearchQueryParams {
        &self.search
    }
}

impl Validate for CreateMutualfundRequest {
    fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        common::validate_length_field(
            &mut errors,
            "fund_name",
            &self.fund_name,
            Some(1),
            Some(300),
        );
        common::validate_length_field(
            &mut errors,
            "dividends",
            &self.dividends,
            None,
            Some(self::MAX_DIVIDENDS_CHARS as u64),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}
#[cfg(test)]
mod tests {
    use {super::*, rust_decimal_macros::dec};

    fn base() -> CreateMutualfundRequest {
        CreateMutualfundRequest {
            trade_date: Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 15)
                .expect("有効な日付 2024-01-15"),
            settlement_date: Date::from_calendar_date(2024, time::Month::try_from(1).unwrap(), 19)
                .expect("有効な日付 2024-01-19"),
            fund_name: "テストファンド".to_string(),
            dividends: Some("再投資型".to_string()),
            account: "特定".parse().expect("valid account"),
            shares: dec!(10000),
            exchange_rate: dec!(1),
            cancellation_unit_price_yen: dec!(15000),
            cancellation_amount_yen: dec!(150000),
            average_acquisition_price_yen: dec!(14000),
            realized_profit_and_loss: dec!(10000),
            taxes: dec!(2000),
            realized_profit_and_loss_after_tax: dec!(8000),
        }
    }

    #[test]
    fn test_create_mutualfund_request_validation() {
        assert!(base().validate().is_ok());

        // fund_name は min=1 のため空文字は NG
        assert!(
            CreateMutualfundRequest {
                fund_name: String::new(),
                ..base()
            }
            .validate()
            .is_err()
        );

        // account の形式は Account の serde(try_from) が JSON 入力時に検証する
        assert!("".parse::<Account>().is_err());

        // dividends は max=100 のため 101 文字は NG
        assert!(
            CreateMutualfundRequest {
                dividends: Some("あ".repeat(101)),
                ..base()
            }
            .validate()
            .is_err()
        );

        // dividends は None でも OK
        assert!(
            CreateMutualfundRequest {
                dividends: None,
                ..base()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn test_mutualfund_search_query_params_delegate_include_flags() {
        let mut params = MutualfundSearchQueryParams::default();
        assert!(!params.should_include_summary());
        assert!(!params.should_include_facets());

        params.search.include_summary = Some(true);
        params.search.include_facets = Some(true);
        assert!(params.should_include_summary());
        assert!(params.should_include_facets());
    }

    #[test]
    fn create_request_keeps_iso_date_json_strings() {
        let request = base();
        let json = serde_json::to_value(&request).expect("serialize request");

        assert_eq!(json["trade_date"], "2024-01-15");
        assert_eq!(json["settlement_date"], "2024-01-19");
        let decoded: CreateMutualfundRequest =
            serde_json::from_value(json).expect("deserialize request");
        assert_eq!(decoded.trade_date, request.trade_date);
        assert_eq!(decoded.settlement_date, request.settlement_date);
    }
}
