use crate::models::common;
use serde::{Deserialize, Serialize};
use shared::value::SecurityCode;
use time::Date;
use utoipa::ToSchema;
use validator::{Validate, ValidationErrors};

#[derive(Serialize, Deserialize, ToSchema)]
pub struct Stock {
    #[serde(with = "crate::models::date_serde")]
    pub date: Date,
    #[schema(value_type = String)]
    pub code: SecurityCode,
    pub name: String,
    pub market_category: String,
    pub industry_category_33: Option<String>,
    pub industry_category_17: Option<String>,
    pub size_category: Option<String>,
    #[schema(value_type = Option<f64>)]
    #[serde(default)]
    pub current_price: Option<rust_decimal::Decimal>,
    #[schema(value_type = Option<f64>)]
    #[serde(default)]
    pub prev_close: Option<rust_decimal::Decimal>,
    #[schema(value_type = Option<String>, format = "date")]
    #[serde(default)]
    pub price_as_of: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct StockCandidates {
    pub items: Vec<Stock>,
    pub total: i64,
    pub truncated: bool,
}

impl crate::db::FromRow for Stock {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        let price_as_of: Option<time::Date> = row.try_get("price_as_of")?;
        Ok(Self {
            date: row.try_get("date")?,
            code: row.try_get("code")?,
            name: row.try_get("name")?,
            market_category: row.try_get("market_category")?,
            industry_category_33: row.try_get("industry_category_33")?,
            industry_category_17: row.try_get("industry_category_17")?,
            size_category: row.try_get("size_category")?,
            current_price: row
                .try_get::<_, Option<crate::db::Numeric>>("current_price")?
                .map(|n| n.0),
            prev_close: row
                .try_get::<_, Option<crate::db::Numeric>>("prev_close")?
                .map(|n| n.0),
            price_as_of: price_as_of.map(|d| d.to_string()),
        })
    }
}

impl Validate for Stock {
    fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        common::validate_length_field(&mut errors, "name", &self.name, Some(1), Some(100));
        common::validate_length_field(
            &mut errors,
            "market_category",
            &self.market_category,
            Some(1),
            Some(50),
        );
        common::validate_length_field(
            &mut errors,
            "industry_category_33",
            &self.industry_category_33,
            None,
            Some(100),
        );
        common::validate_length_field(
            &mut errors,
            "industry_category_17",
            &self.industry_category_17,
            None,
            Some(100),
        );
        common::validate_length_field(
            &mut errors,
            "size_category",
            &self.size_category,
            None,
            Some(50),
        );
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use {super::*, time::Date};
    fn make_stock(code: &str, name: &str, market_category: &str) -> Stock {
        Stock {
            date: Date::from_calendar_date(2025, time::Month::try_from(3).unwrap(), 24)
                .expect("有効な日付 2025-03-24"),
            code: code.parse().expect("有効な銘柄コード"),
            name: name.to_string(),
            market_category: market_category.to_string(),
            industry_category_33: Some("情報・通信業".to_string()),
            industry_category_17: Some("情報通信".to_string()),
            size_category: Some("大型株".to_string()),
            current_price: None,
            prev_close: None,
            price_as_of: None,
        }
    }
    #[test]
    fn test_stock_validation() {
        assert!(
            make_stock("9931", "テスト株式会社", "プライム")
                .validate()
                .is_ok()
        );
        // code の形式は SecurityCode の serde(try_from) が検証する
        assert!("".parse::<SecurityCode>().is_err());
        assert!(make_stock("9931", "", "プライム").validate().is_err());
        assert!(make_stock("9931", "テスト株式会社", "").validate().is_err());
    }
}
