use crate::domain::{
    Dividend, DividendSummary, DomesticStock, DomesticStockSummary, Mutualfund, MutualfundSummary,
};
use crate::tax::tax_amount;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 国内株式の日次集計（表示用グループ行）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DomesticDailySummary {
    pub filter: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub total_realized_profit_and_loss: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub total_taxes: Decimal,
    #[cfg_attr(feature = "utoipa", schema(value_type = f64))]
    pub total_realized_profit_and_loss_after_tax: Decimal,
}

fn sum_rows<T, S: Default>(rows: &[T], mut add: impl FnMut(&mut S, &T)) -> S {
    rows.iter().fold(S::default(), |mut total, row| {
        add(&mut total, row);
        total
    })
}

/// 国内株式の日次集計が行に求める最小の読み出し面。
/// DTO 以外の行型（CSV プレビューなど）にも同じ仕様で集計できるようにする。
pub trait DomesticDailyRow {
    /// 日次グループのキー兼 `DomesticDailySummary::filter` に入る約定日文字列。
    fn daily_key(&self) -> String;
    /// 特定口座（account に「特定」を含む）かどうか。
    fn is_specific_account(&self) -> bool;
    fn realized_profit_and_loss(&self) -> Decimal;
}

impl DomesticDailyRow for DomesticStock {
    #[cfg_attr(
        not(feature = "typed"),
        expect(
            clippy::implicit_clone,
            reason = "typed では trade_date が Date になるため、どちらの型でも文字列にできる to_string で書く"
        )
    )]
    fn daily_key(&self) -> String {
        self.trade_date.to_string()
    }

    fn is_specific_account(&self) -> bool {
        self.account.is_specific()
    }

    fn realized_profit_and_loss(&self) -> Decimal {
        self.realized_profit_and_loss
    }
}

/// 国内株式の日次集計（新しい日付順）。
///
/// trade_date ごとに特定口座（account に「特定」を含む）と NISA 等口座の実現損益を分離し、
/// 特定口座合計がプラスの日だけ `floor(合計 * 税率)` を日次税額とする。
#[must_use]
pub fn domestic_daily<R: DomesticDailyRow>(rows: &[R]) -> Vec<DomesticDailySummary> {
    let mut groups: BTreeMap<String, (Decimal, Decimal)> = BTreeMap::new();
    for row in rows {
        let totals = groups.entry(row.daily_key()).or_default();
        if row.is_specific_account() {
            totals.0 += row.realized_profit_and_loss();
        } else {
            totals.1 += row.realized_profit_and_loss();
        }
    }
    groups
        .into_iter()
        .rev()
        .map(|(date, (specific, tax_exempt))| {
            let profit = specific + tax_exempt;
            let taxes = tax_amount(specific);
            DomesticDailySummary {
                filter: date,
                total_realized_profit_and_loss: profit,
                total_taxes: taxes,
                total_realized_profit_and_loss_after_tax: profit - taxes,
            }
        })
        .collect()
}

/// 日次で集約済みの (特定口座損益合計, NISA等損益合計) から検索全体の合計を算出する。
#[must_use]
pub fn domestic_totals_from_daily_buckets<I>(daily_buckets: I) -> DomesticStockSummary
where
    I: IntoIterator<Item = (Decimal, Decimal)>,
{
    daily_buckets.into_iter().fold(
        DomesticStockSummary::default(),
        |mut total, (specific, nisa)| {
            let profit = specific + nisa;
            let taxes = tax_amount(specific);
            total.total_realized_profit_and_loss += profit;
            total.total_taxes += taxes;
            total.total_realized_profit_and_loss_after_tax += profit - taxes;
            total
        },
    )
}

/// 国内株式の検索条件全体の合計（日次集計の合算）。
#[must_use]
pub fn domestic_total<R: DomesticDailyRow>(rows: &[R]) -> DomesticStockSummary {
    domestic_daily(rows)
        .into_iter()
        .fold(DomesticStockSummary::default(), |mut total, day| {
            total.total_realized_profit_and_loss += day.total_realized_profit_and_loss;
            total.total_taxes += day.total_taxes;
            total.total_realized_profit_and_loss_after_tax +=
                day.total_realized_profit_and_loss_after_tax;
            total
        })
}

/// 配当金の検索条件全体の合計（行の単純合算。backend の summary SQL と同じ仕様）。
#[must_use]
pub fn dividend_totals(rows: &[Dividend]) -> DividendSummary {
    sum_rows(rows, |total: &mut DividendSummary, row| {
        total.total_dividends_before_tax += row.dividends_before_tax;
        total.total_taxes += row.taxes;
        total.total_net_amount_received += row.net_amount_received;
    })
}

/// 投資信託の検索条件全体の合計（行の単純合算。backend の summary SQL と同じ仕様）。
#[must_use]
pub fn mutualfund_totals(rows: &[Mutualfund]) -> MutualfundSummary {
    sum_rows(rows, |total: &mut MutualfundSummary, row| {
        total.total_realized_profit_and_loss += row.realized_profit_and_loss;
        total.total_taxes += row.taxes;
        total.total_realized_profit_and_loss_after_tax += row.realized_profit_and_loss_after_tax;
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::RecordId;
    #[cfg(feature = "typed")]
    use crate::value::UserId;
    use rust_decimal_macros::dec;
    #[cfg(feature = "typed")]
    use time::{Date, Month, OffsetDateTime};

    #[cfg(feature = "typed")]
    fn parse_date(value: &str) -> Date {
        Date::parse(value, &time::format_description::well_known::Iso8601::DATE)
            .expect("valid date")
    }

    fn domestic(date: &str, account: &str, pnl: Decimal, taxes: Decimal) -> DomesticStock {
        DomesticStock {
            id: RecordId::default(),
            #[cfg(feature = "typed")]
            user_id: UserId::default(),
            trade_date: {
                #[cfg(feature = "typed")]
                {
                    parse_date(date)
                }
                #[cfg(not(feature = "typed"))]
                {
                    date.to_string()
                }
            },
            settlement_date: {
                #[cfg(feature = "typed")]
                {
                    parse_date(date)
                }
                #[cfg(not(feature = "typed"))]
                {
                    date.to_string()
                }
            },
            security_code: "1234".parse().expect("valid code"),
            security_name: "テスト".to_string(),
            account: account.parse().expect("valid account"),
            shares: dec!(0),
            asked_price: dec!(0),
            proceeds: dec!(0),
            purchase_price: dec!(0),
            realized_profit_and_loss: pnl,
            taxes,
            realized_profit_and_loss_after_tax: pnl - taxes,
            created_at: {
                #[cfg(feature = "typed")]
                {
                    OffsetDateTime::UNIX_EPOCH
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01T00:00:00Z".to_string()
                }
            },
        }
    }

    #[test]
    fn domestic_daily_groups_by_date_and_taxes_specific_sum() {
        let rows = vec![
            domestic("2024-03-01", "特定口座", dec!(10000), dec!(0)),
            domestic("2024-03-01", "特定口座", dec!(5000), dec!(0)),
            domestic("2024-03-01", "NISA", dec!(2000), dec!(0)),
            domestic("2024-03-02", "特定", dec!(-3000), dec!(0)),
        ];
        let daily = domestic_daily(&rows);
        assert_eq!(daily.len(), 2);
        // day1: 特定 +15000 → floor(15000*0.20315)=3047、NISA +2000 は非課税
        assert_eq!(daily[0].filter, "2024-03-02");
        assert_eq!(daily[0].total_taxes, dec!(0));
        assert_eq!(daily[1].filter, "2024-03-01");
        assert_eq!(daily[1].total_realized_profit_and_loss, dec!(17000));
        assert_eq!(daily[1].total_taxes, dec!(3047));
        assert_eq!(
            daily[1].total_realized_profit_and_loss_after_tax,
            dec!(13953)
        );

        let total = domestic_total(&rows);
        assert_eq!(total.total_realized_profit_and_loss, dec!(14000));
        assert_eq!(total.total_taxes, dec!(3047));
        assert_eq!(total.total_realized_profit_and_loss_after_tax, dec!(10953));
    }

    #[test]
    fn domestic_totals_from_daily_buckets_matches_daily_tax_rule() {
        let total = domestic_totals_from_daily_buckets(vec![
            (dec!(15000), dec!(2000)),
            (dec!(-3000), dec!(0)),
            (dec!(1), dec!(0)),
        ]);
        assert_eq!(total.total_realized_profit_and_loss, dec!(14001));
        assert_eq!(total.total_taxes, dec!(3047));
        assert_eq!(total.total_realized_profit_and_loss_after_tax, dec!(10954));

        let empty = domestic_totals_from_daily_buckets(std::iter::empty());
        assert_eq!(empty, DomesticStockSummary::default());
    }

    fn dividend(before_tax: Decimal, taxes: Decimal) -> Dividend {
        Dividend {
            id: RecordId::default(),
            #[cfg(feature = "typed")]
            user_id: UserId::default(),
            settlement_date: {
                #[cfg(feature = "typed")]
                {
                    Date::from_calendar_date(1970, Month::January, 1).expect("valid date")
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01".to_string()
                }
            },
            product: "国内株式".to_string(),
            account: "特定口座".parse().expect("valid account"),
            security_code: "1234".to_string(),
            security_name: "テスト".to_string(),
            unit_price: dec!(0),
            shares: dec!(0),
            dividends_before_tax: before_tax,
            taxes,
            net_amount_received: before_tax - taxes,
            created_at: {
                #[cfg(feature = "typed")]
                {
                    OffsetDateTime::UNIX_EPOCH
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01T00:00:00Z".to_string()
                }
            },
        }
    }

    fn mutualfund(pnl: Decimal, taxes: Decimal) -> Mutualfund {
        Mutualfund {
            id: RecordId::default(),
            #[cfg(feature = "typed")]
            user_id: UserId::default(),
            trade_date: {
                #[cfg(feature = "typed")]
                {
                    Date::from_calendar_date(1970, Month::January, 1).expect("valid date")
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01".to_string()
                }
            },
            settlement_date: {
                #[cfg(feature = "typed")]
                {
                    Date::from_calendar_date(1970, Month::January, 1).expect("valid date")
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01".to_string()
                }
            },
            fund_name: "テストファンド".to_string(),
            dividends: None,
            account: "特定口座".parse().expect("valid account"),
            shares: dec!(0),
            exchange_rate: dec!(0),
            cancellation_unit_price_yen: dec!(0),
            cancellation_amount_yen: dec!(0),
            average_acquisition_price_yen: dec!(0),
            realized_profit_and_loss: pnl,
            taxes,
            realized_profit_and_loss_after_tax: pnl - taxes,
            created_at: {
                #[cfg(feature = "typed")]
                {
                    OffsetDateTime::UNIX_EPOCH
                }
                #[cfg(not(feature = "typed"))]
                {
                    "1970-01-01T00:00:00Z".to_string()
                }
            },
        }
    }

    #[test]
    fn dividend_totals_sums_each_column() {
        let rows = vec![
            dividend(dec!(1000), dec!(203)),
            dividend(dec!(500), dec!(101)),
        ];
        assert_eq!(
            dividend_totals(&rows),
            DividendSummary {
                total_dividends_before_tax: dec!(1500),
                total_taxes: dec!(304),
                total_net_amount_received: dec!(1196),
            }
        );
    }

    #[test]
    fn mutualfund_totals_sums_each_column() {
        let rows = vec![
            mutualfund(dec!(3000), dec!(609)),
            mutualfund(dec!(-1000), dec!(0)),
        ];
        assert_eq!(
            mutualfund_totals(&rows),
            MutualfundSummary {
                total_realized_profit_and_loss: dec!(2000),
                total_taxes: dec!(609),
                total_realized_profit_and_loss_after_tax: dec!(1391),
            }
        );
    }
}
