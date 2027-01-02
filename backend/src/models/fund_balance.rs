use crate::models::common;
use crate::models::common::{SearchParamsAccessor, SearchQueryParams};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared::value::Account;
use validator::{Validate, ValidationErrors};

use shared::domain::FundPriceSource;
pub use shared::domain::{FundBalance, FundBalanceSummary};

pub(crate) const MAX_DIVIDENDS_COURSE_CHARS: usize = 50;

impl crate::db::FromRow for FundBalance {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            id: row.try_get("id")?,
            user_id: row.try_get("user_id")?,
            fund_name: row.try_get("fund_name")?,
            current_fund_name: row.try_get("current_fund_name")?,
            account: row.try_get("account")?,
            dividends_course: row.try_get("dividends_course")?,
            shares: row.try_get::<_, crate::db::Numeric>("shares")?.0,
            average_purchase_price: row
                .try_get::<_, crate::db::Numeric>("average_purchase_price")?
                .0,
            total_purchase_amount: row
                .try_get::<_, crate::db::Numeric>("total_purchase_amount")?
                .0,
            base_price: row.try_get::<_, crate::db::Numeric>("base_price")?.0,
            base_price_day_change: row
                .try_get::<_, Option<crate::db::Numeric>>("base_price_day_change")?
                .map(|n| n.0),
            base_price_month_change: row
                .try_get::<_, Option<crate::db::Numeric>>("base_price_month_change")?
                .map(|n| n.0),
            market_value: row.try_get::<_, crate::db::Numeric>("market_value")?.0,
            profit_loss: row.try_get::<_, crate::db::Numeric>("profit_loss")?.0,
            profit_loss_rate: row
                .try_get::<_, Option<crate::db::Numeric>>("profit_loss_rate")?
                .map(|n| n.0),
            total_return: row
                .try_get::<_, Option<crate::db::Numeric>>("total_return")?
                .map(|n| n.0),
            price_as_of: row.try_get("price_as_of")?,
            confirmed_price_as_of: row.try_get("confirmed_price_as_of")?,
            price_source: match row.try_get::<_, String>("price_source")?.as_str() {
                "api" => FundPriceSource::Api,
                _ => FundPriceSource::Csv,
            },
            nav_is_latest: row.try_get("nav_is_latest")?,
            expected_nav_date: row.try_get("expected_nav_date")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

impl crate::db::FromRow for FundBalanceSummary {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            priced_purchase_amount: row
                .try_get::<_, Option<crate::db::Numeric>>("priced_purchase_amount")?
                .map(|v| v.0),
            total_market_value: row
                .try_get::<_, crate::db::Numeric>("total_market_value")?
                .0,
            total_purchase_amount: row
                .try_get::<_, crate::db::Numeric>("total_purchase_amount")?
                .0,
            total_daily_change: row
                .try_get::<_, crate::db::Numeric>("total_daily_change")?
                .0,
            latest_nav_count: row.try_get("latest_nav_count")?,
            pending_nav_count: row.try_get("pending_nav_count")?,
            // 自動更新の状況は検索条件に依らないため、別のクエリで取得する
            nav_status: shared::domain::FundNavStatus::default(),
        })
    }
}

/// 投資信託残高作成リクエスト（CSV 1行分）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateFundBalanceRequest {
    pub fund_name: String,
    pub account: Account,
    pub dividends_course: Option<String>,
    pub shares: Decimal,
    pub average_purchase_price: Decimal,
    pub total_purchase_amount: Decimal,
    pub base_price: Decimal,
    pub base_price_day_change: Option<Decimal>,
    pub base_price_month_change: Option<Decimal>,
    pub market_value: Decimal,
    pub profit_loss: Decimal,
    pub profit_loss_rate: Option<Decimal>,
    pub total_return: Option<Decimal>,
    #[serde(default, with = "shared::domain::date_serde::option")]
    pub csv_price_as_of: Option<time::Date>,
    #[serde(default, with = "shared::domain::date_serde::option")]
    pub balance_as_of: Option<time::Date>,
}

impl Validate for CreateFundBalanceRequest {
    fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        common::validate_length_field(
            &mut errors,
            "fund_name",
            &self.fund_name,
            Some(1),
            Some(200),
        );
        common::validate_length_field(
            &mut errors,
            "dividends_course",
            &self.dividends_course,
            None,
            Some(self::MAX_DIVIDENDS_COURSE_CHARS as u64),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// 投資信託残高一覧の検索クエリパラメータ
///
/// fund_balances の日付列は price_as_of（基準価額の基準日）だが日付条件は提供しない
#[derive(Debug, Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FundBalanceSearchQueryParams {
    #[serde(flatten)]
    pub search: SearchQueryParams,
    /// ファンド名での絞り込み
    pub fund_name: Option<String>,
    /// 口座区分での絞り込み
    pub account: Option<String>,
}

impl SearchParamsAccessor for FundBalanceSearchQueryParams {
    fn search_params(&self) -> &SearchQueryParams {
        &self.search
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use shared::value::{RecordId, UserId};

    fn base() -> CreateFundBalanceRequest {
        CreateFundBalanceRequest {
            fund_name: "テストファンド".to_string(),
            account: "特定".parse().expect("valid account"),
            dividends_course: None,
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            total_purchase_amount: dec!(100000),
            base_price: dec!(11000),
            base_price_day_change: None,
            base_price_month_change: None,
            market_value: dec!(110000),
            profit_loss: dec!(10000),
            profit_loss_rate: None,
            total_return: None,
            csv_price_as_of: None,
            balance_as_of: None,
        }
    }

    #[test]
    fn dividends_course_length_is_validated() {
        let mut request = base();
        request.dividends_course = Some("あ".repeat(50));
        assert!(request.validate().is_ok());
        request.dividends_course = Some("あ".repeat(51));
        assert!(request.validate().is_err());
    }

    #[test]
    fn fund_name_length_is_validated() {
        assert!(base().validate().is_ok());
        assert!(
            CreateFundBalanceRequest {
                fund_name: String::new(),
                ..base()
            }
            .validate()
            .is_err()
        );
        assert!(
            CreateFundBalanceRequest {
                fund_name: "あ".repeat(200),
                ..base()
            }
            .validate()
            .is_ok()
        );
        assert!(
            CreateFundBalanceRequest {
                fund_name: "あ".repeat(201),
                ..base()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn price_source_wire_values_are_accepted() {
        assert_eq!(
            serde_json::from_str::<FundPriceSource>("\"api\"").expect("api は受け付ける"),
            FundPriceSource::Api
        );
        assert_eq!(
            serde_json::from_str::<FundPriceSource>("\"csv\"").expect("csv は受け付ける"),
            FundPriceSource::Csv
        );
    }

    fn balance(price_source: FundPriceSource) -> FundBalance {
        FundBalance {
            current_fund_name: None,
            id: RecordId::from(uuid::Uuid::nil()),
            user_id: UserId::from(uuid::Uuid::nil()),
            fund_name: "テストファンド".to_string(),
            account: "特定".parse().expect("valid account"),
            dividends_course: None,
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            total_purchase_amount: dec!(100000),
            base_price: dec!(11000),
            base_price_day_change: None,
            base_price_month_change: None,
            market_value: dec!(110000),
            profit_loss: dec!(10000),
            profit_loss_rate: None,
            total_return: None,
            price_as_of: time::Date::from_calendar_date(2024, time::Month::January, 15)
                .expect("有効な日付"),
            confirmed_price_as_of: None,
            price_source,
            nav_is_latest: true,
            expected_nav_date: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn price_source_api_round_trips() {
        let json = serde_json::to_value(balance(FundPriceSource::Api)).expect("シリアライズできる");
        assert_eq!(json["price_source"], "api");
        let decoded: FundBalance = serde_json::from_value(json).expect("デシリアライズできる");
        assert_eq!(decoded.price_source, FundPriceSource::Api);
    }

    #[test]
    fn missing_price_source_falls_back_to_csv() {
        let mut json =
            serde_json::to_value(balance(FundPriceSource::Api)).expect("シリアライズできる");
        json.as_object_mut()
            .expect("オブジェクト")
            .remove("price_source");
        let decoded: FundBalance = serde_json::from_value(json).expect("デシリアライズできる");
        assert_eq!(decoded.price_source, FundPriceSource::Csv);
    }
}
