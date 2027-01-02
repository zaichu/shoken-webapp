#[path = "integration.rs"]
mod integration;

use crate::api::ApiError;
use crate::api::dto::AssetBalanceSummary;
use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::format::*;
use crate::features::asset_balance::fund::{AssetSearch, FundBalanceRow};
use crate::features::asset_balance::holdings::*;
use crate::features::asset_balance::model;
use crate::features::asset_balance::model::KpiHolding;
use crate::features::asset_balance::portfolio::SortTarget;
use crate::features::asset_balance::portfolio::{SortKey, SortOrder};
use crate::features::asset_balance::search;
use crate::features::asset_balance::store::{self, *};
use crate::features::dividend_per_share::DividendMaps;
use crate::session::{Generation, SessionStore};
use crate::testing::asset_balance::*;
use crate::ui::format;
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::HashMap;

fn text_search(text: &str) -> AssetSearch {
    AssetSearch {
        text: text.to_string(),
        ..Default::default()
    }
}

fn filtered_views(rows: &[AssetBalanceRow], search: &AssetSearch) -> Vec<HoldingView> {
    search::filter_asset_balances(rows, search)
        .into_iter()
        .map(holding_view)
        .collect()
}

#[test]
fn stale_asset_balance_result_is_rejected_after_same_or_different_user_login() {
    let owner = Owner::new();
    owner.with(|| {
        for next_user in [user("alice"), user("bob")] {
            let session = SessionStore::new();
            session.user.set(Some(user("alice")));
            let fetch_generation = session.generation.get_untracked();

            session.mark_unauthenticated();
            session.user.set(Some(next_user));

            assert!(!session.is_current(fetch_generation));
        }
    });
}

#[test]
fn unauthorized_asset_balance_error_uses_expected_message() {
    assert_eq!(ApiError::http(401).message(), "認証が必要です");
}

#[test]
fn holding_dividend_matches_component_cases() {
    let maps = DividendMaps {
        per_share: HashMap::from([("9904".to_string(), 50.0), ("9914".to_string(), 360.0)]),
        status: HashMap::from([
            ("0001".to_string(), "pending".to_string()),
            ("0002".to_string(), "error".to_string()),
            ("0003".to_string(), "zero".to_string()),
        ]),
        responded: true,
        ..DividendMaps::default()
    };
    let with_data = holding_dividend("9904", 100.0, 2500.0, &maps);
    assert_eq!(with_data.per_share, Some(50.0));
    assert_eq!(with_data.annual, Some(5000.0));
    assert_eq!(with_data.yield_value, Some(2.0));
    assert_ne!(format_dividend_yield(&with_data), "");

    let missing = holding_dividend("9999", 10.0, 100.0, &maps);
    assert_eq!(missing.per_share, None);
    assert_eq!(
        format_dividend_per_share(&missing, 0),
        crate::ui::labels::MISSING
    );

    let pending = holding_dividend("0001", 10.0, 100.0, &maps);
    assert_eq!(format_dividend_per_share(&pending, 0), "取得中…");

    let error = holding_dividend("0002", 10.0, 100.0, &maps);
    assert_eq!(format_dividend_annual(&error), crate::ui::labels::MISSING);

    let zero = holding_dividend("0003", 10.0, 100.0, &maps);
    assert_eq!(zero.per_share, Some(0.0));
    assert_eq!(zero.annual, Some(0.0));
    assert_eq!(format_dividend_per_share(&zero, 0), "無配");
    assert_eq!(zero.yield_value, Some(0.0));

    let zero_price = holding_dividend("9904", 10.0, 0.0, &maps);
    assert_eq!(zero_price.yield_value, None);

    let mut maps = maps;
    maps.per_share.insert("0004".to_string(), 30.0);
    maps.status
        .insert("0004".to_string(), "pending".to_string());
    let pending_with_value = holding_dividend("0004", 10.0, 100.0, &maps);
    assert_eq!(pending_with_value.per_share, None);
    assert_eq!(pending_with_value.annual, None);
    assert_eq!(pending_with_value.yield_value, None);

    for pending in [
        holding_dividend("0001", 10.0, 100.0, &maps),
        pending_with_value,
    ] {
        assert_eq!(format_dividend_per_share(&pending, 0), "取得中…");
        assert_eq!(format_dividend_annual(&pending), "取得中…");
        assert_eq!(format_dividend_yield(&pending), "取得中…");
    }
    let error = holding_dividend("0002", 10.0, 100.0, &maps);
    assert_eq!(
        format_dividend_per_share(&error, 0),
        crate::ui::labels::MISSING
    );
    assert_eq!(format_dividend_annual(&error), crate::ui::labels::MISSING);
    assert_eq!(format_dividend_yield(&error), crate::ui::labels::MISSING);
}

#[test]
fn security_name_normalization_cases() {
    assert_eq!(model::normalize_display_name("ＸＹＺ"), "XYZ");
    assert_eq!(model::normalize_display_name("架空自動車"), "架空自動車");
    assert_eq!(model::normalize_security_code(" 9904: 架空自動車 "), "9904");
}

#[test]
fn filtered_portfolio_keeps_all_holdings_totals_while_searching() {
    let owner = Owner::new();
    owner.with(|| {
        let mut toyota = balance_row(9904);
        toyota.security_name = "架空自動車".to_string();
        toyota.total_purchase_amount = rust_decimal_macros::dec!(100000);
        let mut syn_electronics = balance_row(9914);
        syn_electronics.security_name = "架空エレクトロニクス".to_string();
        syn_electronics.total_purchase_amount = rust_decimal_macros::dec!(200000);
        let saved_rows = [toyota, syn_electronics];
        let views = self::filtered_views(&saved_rows, &self::text_search("9904"));
        let all_views = store::all_portfolio_views(&saved_rows);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].code, "9904");
        // 集計は絞り込み前の全保有分を使う
        assert_eq!(all_views.len(), 2);

        // PortfolioSummary と同じ手順で画面に出る金額を計算する
        let kpi_holdings: Vec<KpiHolding> = all_views
            .iter()
            .map(|view| KpiHolding {
                security_code: view.code.clone(),
                shares: dec_to_f64(&view.shares),
                total_purchase_amount: dec_to_f64(&view.purchase),
            })
            .collect();
        let total_purchase = model::total_purchase_amount(&kpi_holdings);
        let dividends = RwSignal::new(DividendMaps {
            per_share: HashMap::from([("9904".to_string(), 50.0)]),
            status: HashMap::new(),
            responded: true,
            ..DividendMaps::default()
        });
        let kpi = Memo::new(move |_| {
            model::calculate_portfolio_kpi(&kpi_holdings, &dividends.get().per_share)
        });

        // 検索中も合計取得総額・含み損益は全保有分のまま
        assert_eq!(total_purchase, 300_000.0);
        kpi.with(|kpi| {
            assert_eq!(kpi.total_purchase_amount, 300_000.0);
            assert_eq!(kpi.total_annual_dividends, Some(5000.0));
            assert_eq!(kpi.dividend_yield, Some(5.0));
            assert_eq!(kpi.holdings_count, 2);
        });
        let totals = model::stock_summary(&saved_rows.each_ref(), None);
        assert_eq!(totals.market, Some(rust_decimal_macros::dec!(520000)));

        let mut first = balance_row(9904);
        first.security_name = "Decimal 検証対象 A".to_string();
        first.total_purchase_amount = rust_decimal_macros::dec!(1000.05);
        let mut second = balance_row(9914);
        second.security_name = "Decimal 検証対象 B".to_string();
        second.total_purchase_amount = rust_decimal_macros::dec!(2000.15);
        let decimal_saved = [first, second];
        let decimal_views = self::filtered_views(&decimal_saved, &self::text_search("検証対象"));
        assert_eq!(decimal_views.len(), 2);
        let decimal_all = store::all_portfolio_views(&decimal_saved);
        let decimal_holdings: Vec<KpiHolding> = decimal_all
            .iter()
            .map(|view| KpiHolding {
                security_code: view.code.clone(),
                shares: dec_to_f64(&view.shares),
                total_purchase_amount: dec_to_f64(&view.purchase),
            })
            .collect();
        let decimal_total = model::total_purchase_amount(&decimal_holdings);
        assert_eq!(decimal_total, 3000.2);
    });
}

#[test]
fn unit_price_formatter_keeps_the_same_decimal_places() {
    // 列の中の小数桁をそろえる(整数円の値しかない列には .00 を付けない)
    assert_eq!(format::unit_price_decimals([5997.6, 187.36].into_iter()), 2);
    assert_eq!(format::unit_price_decimals([2500.0, 3000.0].into_iter()), 0);
    assert_eq!(format::unit_price_decimals([5997.6, 2500.0].into_iter()), 1);
}

#[test]
fn dividend_maps_apply_only_to_current_generation() {
    let owner = Owner::new();
    owner.with(|| {
        let balances: RwSignal<BalanceSlot> = RwSignal::new(None);
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let fresh = DividendMaps {
            per_share: HashMap::from([("9904".to_string(), 50.0)]),
            status: HashMap::new(),
            responded: true,
            ..DividendMaps::default()
        };
        apply_dividend_maps(&balances, &dividends, Generation::new(7), fresh.clone());
        assert!(balances.get_untracked().is_none());
        assert!(dividends.get_untracked().per_share.is_empty());
        balances.set(Some((
            Generation::new(7),
            Ok(LoadedAssetBalances {
                rows: vec![],
                total: 0,
                summary: None,
                truncated: false,
            }),
        )));
        apply_dividend_maps(&balances, &dividends, Generation::new(8), fresh.clone());
        assert!(dividends.get_untracked().per_share.is_empty());
        apply_dividend_maps(&balances, &dividends, Generation::new(7), fresh);
        assert_eq!(dividends.get_untracked().per_share.get("9904"), Some(&50.0));
    });
}

#[test]
fn dividend_update_does_not_notify_balance_view() {
    // 配当更新で balances の購読者(ページ側の動的 view)を再実行させないこと。
    // 再実行されると子コンポーネントが作り直され、開閉状態が失われる。
    let owner = Owner::new();
    owner.with(|| {
        let balances: RwSignal<BalanceSlot> = RwSignal::new(Some((
            Generation::new(7),
            Ok(LoadedAssetBalances {
                rows: vec![],
                total: 0,
                summary: None,
                truncated: false,
            }),
        )));
        let dividends: RwSignal<DividendMaps> = RwSignal::new(DividendMaps::default());
        let runs = RwSignal::new(0u32);
        let balance_view = Memo::new(move |_| {
            runs.update(|count| *count += 1);
            balances.get().is_some()
        });
        assert!(balance_view.get());

        apply_dividend_maps(
            &balances,
            &dividends,
            Generation::new(7),
            DividendMaps {
                per_share: HashMap::from([("9904".to_string(), 50.0)]),
                status: HashMap::new(),
                responded: true,
                ..DividendMaps::default()
            },
        );

        assert!(balance_view.get());
        assert_eq!(runs.get_untracked(), 1);
        assert_eq!(dividends.get_untracked().per_share.get("9904"), Some(&50.0));
    });
}

// 表示単位は集計(サマリー)だけに使い、明細の行は1円単位のまま出す
#[test]
fn summary_valuation_follows_the_amount_unit_while_row_values_stay_fixed() {
    use crate::settings;
    use crate::settings::AmountUnit;
    let unit = settings::amount_unit_signal();
    unit.set(AmountUnit::Man);
    let row_before = format_row_valuation_amount(Some(dec!(60000)));
    unit.set(AmountUnit::Yen);
    let yen_summary = format_valuation_amount(Some(dec!(60000)));
    assert_eq!(yen_summary, row_before);
    unit.set(AmountUnit::Man);
    let summary = format_valuation_amount(Some(dec!(60000)));
    let row = format_row_valuation_amount(Some(dec!(60000)));
    assert_ne!(yen_summary, summary);
    assert_eq!(row_before, row);
    unit.set(AmountUnit::Yen);
}

#[test]
fn valuation_tone_is_decided_by_rounded_amount() {
    assert_eq!(valuation_tone(Some(dec!(-0.4))), SummaryTone::Neutral);
    assert_eq!(valuation_tone(Some(dec!(0.4))), SummaryTone::Neutral);
    assert_eq!(valuation_tone(Some(dec!(0))), SummaryTone::Neutral);
    assert_eq!(valuation_tone(None), SummaryTone::Neutral);
    assert_eq!(valuation_tone(Some(dec!(-0.5))), SummaryTone::Loss);
    assert_eq!(valuation_tone(Some(dec!(-1))), SummaryTone::Loss);
    assert_eq!(valuation_tone(Some(dec!(0.5))), SummaryTone::Gain);
}

#[test]
fn rate_tone_uses_raw_value_not_yen_rounding() {
    assert_eq!(rate_tone(Some(-0.4)), SummaryTone::Loss);
    assert_eq!(rate_tone(Some(0.4)), SummaryTone::Gain);
    assert_eq!(rate_tone(Some(0.0)), SummaryTone::Neutral);
    assert_eq!(rate_tone(None), SummaryTone::Neutral);
    assert_eq!(rate_tone(Some(f64::NAN)), SummaryTone::Neutral);
}

#[test]
fn price_date_representative_picks_the_most_common_date() {
    // 最多の日付を代表にする。見出しはこの日付を出す
    assert_eq!(
        price_date_representative(["2025-10-10", "2025-10-08", "2025-10-10", ""].into_iter()),
        Some("2025-10-10")
    );
    // 同数なら新しい日付を代表にする
    assert_eq!(
        price_date_representative(["2025-10-08", "2025-10-10"].into_iter()),
        Some("2025-10-10")
    );
    assert_eq!(
        price_date_representative(["2025-10-10"].into_iter()),
        Some("2025-10-10")
    );
    assert_eq!(price_date_representative(std::iter::empty()), None);
}

#[test]
fn sort_key_value_round_trips() {
    for key in SortKey::ALL {
        assert_eq!(SortKey::from_value(key.value()), Some(key));
        assert_ne!(key.label(), "");
    }
    assert_eq!(SortKey::from_value("unknown"), None);
}

#[test]
fn sort_labels_distinguish_each_option() {
    // 同じラベルが並ぶとシートの並べ替え一覧で項目を区別できない
    let labels: Vec<&str> = SortKey::ALL.iter().map(|key| key.label()).collect();
    for (index, label) in labels.iter().enumerate() {
        assert!(!labels[..index].contains(label), "{label}");
    }
    for key in SortKey::ALL {
        assert_ne!(SortOrder::Desc.label(key), SortOrder::Asc.label(key));
    }
}

#[test]
fn toggling_choices_keeps_other_values_until_all_is_selected() {
    use crate::support::list_search;
    let mut list = vec!["特定".to_string(), "一般".to_string()];
    list_search::toggle_choice(&mut list, "NISA".into());
    list_search::toggle_choice(&mut list, "一般".into());
    assert_eq!(list, ["特定", "NISA"]);
    list_search::toggle_choice(&mut list, String::new());
    assert_eq!(list, [] as [String; 0]);
}

#[test]
fn asset_sheet_draft_apply_matches_direct_search() {
    let owner = Owner::new();
    owner.with(|| {
        let mut first = balance_row(9904);
        first.security_name = "架空自動車".to_string();
        let mut second = balance_row(9914);
        second.security_name = "架空エレクトロニクス".to_string();
        let rows = [first, second];

        let search = RwSignal::new(AssetSearch::default());
        let draft = AssetSearch {
            text: "9904".to_string(),
            ..Default::default()
        };
        super::search_bar::apply_asset_sheet_draft(search, &draft);
        let applied = self::filtered_views(&rows, &search.get_untracked());
        let direct = self::filtered_views(&rows, &draft);
        assert_eq!(applied.len(), direct.len());
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].code, direct[0].code);
    });
}

#[test]
fn asset_dialog_clear_resets_search_but_keeps_sort() {
    let owner = Owner::new();
    owner.with(|| {
        let draft = RwSignal::new(AssetSearch {
            text: "9904".to_string(),
            accounts: vec!["特定".to_string()],
            ..Default::default()
        });
        let sort_key = RwSignal::new(SortKey::MarketValue);
        let sort_order = RwSignal::new(SortOrder::Desc);
        sort_key.set(SortKey::ProfitLoss);
        sort_order.set(SortOrder::Asc);
        super::search_bar::clear_asset_dialog_draft(draft);
        assert!(draft.with(super::super::fund::AssetSearch::is_empty));
        assert_eq!(sort_key.get_untracked(), SortKey::ProfitLoss);
        assert_eq!(sort_order.get_untracked(), SortOrder::Asc);
    });
}

#[test]
fn filtered_portfolio_keeps_values_and_ids_for_same_code_across_accounts() {
    let mut tokutei = crate::testing::asset_balance::balance_row(9904);
    tokutei.id = "id-tokutei".to_string().into();
    tokutei.account = Some("特定".parse().unwrap());
    tokutei.shares = rust_decimal_macros::dec!(100);
    let mut nisa = crate::testing::asset_balance::balance_row(9904);
    nisa.id = "id-nisa".to_string().into();
    nisa.account = Some("NISA".parse().unwrap());
    nisa.shares = rust_decimal_macros::dec!(40);
    nisa.total_purchase_amount = rust_decimal_macros::dec!(100000);

    let rows = [nisa, tokutei];
    let views = self::filtered_views(&rows, &AssetSearch::default());

    assert_eq!(views.len(), 2);
    assert_eq!(views[0].id, Some("id-nisa".to_string()));
    assert_eq!(views[0].account.as_deref(), Some("NISA"));
    assert_eq!(views[0].shares, dec!(40));
    assert_eq!(views[0].purchase, dec!(100_000));
    assert_eq!(views[1].id, Some("id-tokutei".to_string()));
    assert_eq!(views[1].account.as_deref(), Some("特定"));
    assert_eq!(views[1].shares, dec!(100));
}

#[test]
fn filtered_views_are_subset_of_all_views() {
    let mut first = crate::testing::asset_balance::balance_row(9904);
    first.security_name = "架空自動車".to_string();
    let second = crate::testing::asset_balance::balance_row(9914);
    let rows = [first, second];
    let search = self::text_search("9904");

    let views = self::filtered_views(&rows, &search);
    let all_views = store::all_portfolio_views(&rows);
    assert_eq!(views.len(), 1);
    assert_eq!(all_views.len(), 2);
    assert!(
        views
            .iter()
            .all(|view| all_views.iter().any(|all| all.code == view.code)),
        "検索結果は全保有分の中にある"
    );
}

#[test]
fn stock_pending_and_as_of_use_priced_rows_and_api_totals() {
    let owner = Owner::new();
    owner.with(|| {
        // 読み込み済み行は価格あり1件だけだが、API 集計は価格なし行を含む
        let resolved = ResolvedAssetBalance {
            rows: vec![balance_row(9904)],
            warning: None,
            fallback_totals: Some(AssetBalanceSummary {
                total_market_value: rust_decimal_macros::dec!(260000),
                total_purchase_amount: rust_decimal_macros::dec!(100),
                total_daily_change: rust_decimal_macros::dec!(0),
                priced_market_value: rust_decimal_macros::dec!(260000),
                priced_purchase_amount: rust_decimal_macros::dec!(60),
                has_missing_daily_change: false,
                total_profit_loss: None,
                daily_change_count: None,
            }),
        };
        // 行外の価格なし銘柄も更新待ちとして扱う
        assert!(super::summary::stock_pending_from_parts(
            &resolved.rows,
            resolved.fallback_totals.as_ref()
        ));

        // 通常時は行から価格なし判定を出す
        let mut unpriced = balance_row(9914);
        unpriced.current_price = rust_decimal_macros::dec!(0);
        let resolved = ResolvedAssetBalance {
            rows: vec![balance_row(9904), unpriced],
            warning: None,
            fallback_totals: None,
        };
        assert!(super::summary::stock_pending_from_parts(
            &resolved.rows,
            resolved.fallback_totals.as_ref()
        ));
    });
}

#[test]
fn asset_balance_result_applies_within_the_same_generation() {
    let owner = Owner::new();
    owner.with(|| {
        let session = SessionStore::new();
        session.user.set(Some(user("alice")));
        let generation = session.generation.get_untracked();
        assert!(session.is_current(generation));
    });
}

#[test]
fn day_change_row_amount_always_carries_yen_sign() {
    assert!(format_signed_row_valuation_amount(Some(dec!(23))).starts_with('+'));
    assert!(format_signed_row_valuation_amount(Some(dec!(-12))).starts_with('-'));
    assert!(!format_signed_row_valuation_amount(Some(dec!(0))).starts_with('+'));
    assert!(format_signed_row_valuation_amount(None).contains('—'));
}

#[test]
fn price_date_outliers_flags_only_rows_different_from_the_representative() {
    // 代表(見出しに出す日付)と違う行だけ true。代表は呼び出し側が決める
    let representative = Some("2026-10-19");
    let dates = vec![
        Some("2026-10-19".to_string()),
        Some("2026-10-15".to_string()),
        Some("2026-10-19".to_string()),
        None,
    ];
    assert_eq!(
        price_date_outliers(&dates, representative),
        vec![false, true, false, false]
    );

    // 全部同じ日付ならどの行にも日付を出さない
    let same = vec![
        Some("2026-10-19".to_string()),
        Some("2026-10-19".to_string()),
    ];
    assert_eq!(
        price_date_outliers(&same, representative),
        vec![false, false]
    );

    // 絞り込みで代表の行が残らなくても、見出しの日付を基準に比較する
    let filtered = vec![Some("2026-10-15".to_string())];
    assert_eq!(price_date_outliers(&filtered, representative), vec![true]);

    // 日付の無い行は日付を出さない
    let none: Vec<Option<String>> = vec![None, None];
    assert_eq!(
        price_date_outliers(&none, representative),
        vec![false, false]
    );
    assert_eq!(
        price_date_outliers(&dates, None),
        vec![true, true, true, false]
    );
}

#[test]
fn unified_row_carries_account_course_and_day_change_into_columns() {
    let fund = super::asset_columns::unified_from_fund(
        &crate::features::asset_balance::fund::FundView {
            id: Some("fund-1".to_string()),
            name: "ファンドA".to_string(),
            account: "NISA成長投資枠".to_string(),
            course: Some("再投資型".to_string()),
            multiple_balances: false,
            shares: dec!(10000),
            average_purchase_price: dec!(10000),
            purchase: dec!(100_000),
            base_price: Some(dec!(11000)),
            base_price_day_change: Some(dec!(50)),
            base_price_month_change: None,
            market_value: Some(dec!(110_000)),
            profit_loss: Some(dec!(10000)),
            profit_loss_rate: Some(10.0),
            total_return: None,
            price_as_of: Some("2026-10-19".to_string()),
            price_source: crate::api::dto::FundPriceSource::Api,
            is_nav_latest: true,
            expected_nav_date: None,
        },
        &DividendMaps::default(),
    );
    assert_eq!(fund.account.as_deref(), Some("NISA成長投資枠"));
    // 投資信託の行にコードは無い(表では空欄)。行メタはコース、口座は札で出す
    assert!(fund.code.is_none());
    assert_eq!(fund.sub, "再投資型");
    assert_eq!(fund.course.as_deref(), Some("再投資型"));
    assert_eq!(fund.day_change, Some(dec!(50)));
    assert_eq!(fund.price_as_of.as_deref(), Some("2026-10-19"));
    // 投信の行は前日比の横に基準日を出さない(基準日は title にだけ入れる)
    assert!(!fund.date_outlier);

    // 国内株式は分配金が無い(表では「—」)。口座は行が持っていれば札で出す
    let mut stock_row = balance_row(9904);
    stock_row.account = Some("特定".parse().unwrap());
    let stock = super::asset_columns::unified_from_stock(
        &holding_view(&stock_row),
        &DividendMaps::default(),
    );
    assert_eq!(stock.code.as_deref(), Some("9904"));
    assert_eq!(stock.account.as_deref(), Some("特定"));
    assert_eq!(stock.sub, "9904");
    assert!(stock.course.is_none());
    assert_eq!(stock.day_change, Some(dec!(50)));
    assert_eq!(stock.price_as_of.as_deref(), Some("2024-01-16"));

    // 口座を持たない行(旧データ)は表・行メタとも「—」相当
    let stock = super::asset_columns::unified_from_stock(
        &holding_view(&balance_row(9904)),
        &DividendMaps::default(),
    );
    assert!(stock.account.is_none());
    assert_eq!(stock.sub, "9904");

    // 取得できない銘柄の1株配当は出さない
    let dividend = stock.dividend().expect("株式の行は1株配当を持つ");
    assert_eq!(dividend.per_share, None);
    assert_eq!(dividend.annual, None);

    // 取得できた銘柄は1株配当と年間配当が整合する(年間配当 = 1株配当 × 数量)
    let maps = DividendMaps {
        per_share: HashMap::from([("9904".to_string(), 50.0)]),
        status: HashMap::new(),
        responded: true,
        ..DividendMaps::default()
    };
    let stock = super::asset_columns::unified_from_stock(&holding_view(&balance_row(9904)), &maps);
    let dividend = stock.dividend().expect("株式の行は1株配当を持つ");
    assert_eq!(dividend.per_share, Some(50.0));
    assert_eq!(dividend.annual, Some(5000.0));

    // 投資信託の行は1株配当を持たない
    assert!(fund.dividend().is_none());
}

fn fund_view_nav(
    name: &str,
    price_source: crate::api::dto::FundPriceSource,
    is_nav_latest: bool,
    day_change: Option<Decimal>,
    price_as_of: Option<String>,
    expected_nav_date: Option<String>,
) -> crate::features::asset_balance::fund::FundView {
    crate::features::asset_balance::fund::FundView {
        id: Some(format!("fund-{name}")),
        name: name.to_string(),
        account: "NISA".to_string(),
        course: None,
        multiple_balances: false,
        shares: dec!(10000),
        average_purchase_price: dec!(10000),
        purchase: dec!(100_000),
        base_price: Some(dec!(11000)),
        base_price_day_change: day_change,
        base_price_month_change: None,
        market_value: Some(dec!(110_000)),
        profit_loss: Some(dec!(10000)),
        profit_loss_rate: Some(10.0),
        total_return: None,
        price_as_of,
        price_source,
        is_nav_latest,
        expected_nav_date,
    }
}

#[test]
fn unified_row_hides_day_change_and_marks_pending_for_stale_fund_nav() {
    let view = fund_view_nav(
        "ファンドB",
        crate::api::dto::FundPriceSource::Csv,
        false,
        Some(dec!(50)),
        Some("2026-10-10".to_string()),
        Some("2026-10-17".to_string()),
    );
    let row = super::asset_columns::unified_from_fund(&view, &DividendMaps::default());
    assert!(row.nav_pending);
    assert_eq!(row.day_change, None);
    assert!(row.day_change_title.unwrap().contains("更新待ち"));
}

fn fund_saved_row(
    name: &str,
    source: &str,
    latest: bool,
    change: Option<i64>,
    asof: &str,
) -> FundBalanceRow {
    serde_json::from_value(serde_json::json!({
        "id": format!("fund-{name}"),
        "fund_name": name,
        "dividends_course": null,
        "account": "特定",
        "shares": 10000,
        "average_purchase_price": 10000,
        "total_purchase_amount": 1000,
        "base_price": 11000,
        "base_price_day_change": change,
        "base_price_month_change": null,
        "market_value": 1100,
        "profit_loss": 100,
        "profit_loss_rate": 10.0,
        "total_return": null,
        "price_as_of": asof,
        "price_source": source,
        "nav_is_latest": latest,
        "expected_nav_date": null,
        "created_at": "2026-10-17T00:00:00Z",
    }))
    .unwrap()
}

#[test]
fn fund_pending_flags_stale_nav() {
    // 更新待ちの行があれば帯に小さく出す
    let resolved = ResolvedFundBalance {
        rows: vec![
            fund_saved_row("ファンドA", "api", true, Some(100), "2026-10-17"),
            fund_saved_row("ファンドB", "api", false, Some(50), "2026-10-10"),
            fund_saved_row("ファンドC", "csv", true, Some(30), "2026-10-17"),
        ],
        warning: None,
        fallback_totals: None,
    };
    assert!(super::summary::fund_has_pending(&resolved));

    // すべて最新なら更新待ちは出さない
    let all_latest = ResolvedFundBalance {
        rows: vec![fund_saved_row(
            "ファンドA",
            "api",
            true,
            Some(100),
            "2026-10-17",
        )],
        warning: None,
        fallback_totals: None,
    };
    assert!(!super::summary::fund_has_pending(&all_latest));
}

#[test]
fn combined_band_pending_unifies_stock_and_fund_flags() {
    use crate::features::asset_balance::model;
    let owner = Owner::new();
    owner.with(|| {
        let priced = balance_row(9904);
        let mut unpriced = balance_row(9914);
        unpriced.current_price = rust_decimal_macros::dec!(0);
        let unpriced = unpriced;
        let latest_fund = ResolvedFundBalance {
            rows: vec![fund_saved_row(
                "ファンドA",
                "api",
                true,
                Some(100),
                "2026-10-17",
            )],
            warning: None,
            fallback_totals: None,
        };
        let stale_fund = ResolvedFundBalance {
            rows: vec![fund_saved_row(
                "ファンドB",
                "api",
                false,
                Some(50),
                "2026-10-10",
            )],
            warning: None,
            fallback_totals: None,
        };
        let stock_ok =
            super::summary::stock_pending_from_parts(std::slice::from_ref(&priced), None);
        let stock_missing =
            super::summary::stock_pending_from_parts(std::slice::from_ref(&unpriced), None);
        assert!(!stock_ok);
        assert!(stock_missing);
        assert!(!super::summary::fund_has_pending(&latest_fund));
        assert!(super::summary::fund_has_pending(&stale_fund));
        assert!(!model::valuation_has_pending(
            stock_ok,
            super::summary::fund_has_pending(&latest_fund)
        ));
        assert!(model::valuation_has_pending(
            stock_missing,
            super::summary::fund_has_pending(&latest_fund)
        ));
        assert!(model::valuation_has_pending(
            stock_ok,
            super::summary::fund_has_pending(&stale_fund)
        ));
    });
}

#[test]
fn fund_band_pending_replaces_title_notes() {
    // タイトルに件数も注記も出さない代わり、帯のラベル横に更新待ちを出す
    let resolved = ResolvedFundBalance {
        rows: vec![
            fund_saved_row("A", "api", true, Some(100), "2026-10-17"),
            fund_saved_row("B", "csv", false, Some(50), "2026-10-10"),
        ],
        warning: None,
        fallback_totals: None,
    };
    assert!(super::summary::fund_has_pending(&resolved));
}

#[test]
fn all_accounts_wait_for_both_lists_and_drop_only_missing_selections() {
    fn single<T, S>(row: T) -> LoadedRows<T, S> {
        LoadedRows {
            rows: vec![row],
            total: 1,
            summary: None,
            truncated: false,
        }
    }

    Owner::new().with(|| {
        let holdings = Holdings::default();
        let generation = Generation::default().next();
        let options = || super::available_accounts(holdings, super::AssetKind::All, generation);
        let set_stock = |account: &str| {
            let mut stock = balance_row(9904);
            stock.account = Some(account.parse().unwrap());
            holdings.balances.set(Some((generation, Ok(single(stock)))));
        };
        set_stock("一般");
        assert!(options().is_none());
        let funds = single(fund_row("1100", "100", None));
        holdings
            .funds
            .set(Some((Generation::default(), Ok(funds.clone()))));
        assert!(options().is_none());
        holdings.funds.set(Some((generation, Ok(funds))));
        let search = RwSignal::new(AssetSearch {
            accounts: vec!["特定".into(), "一般".into(), "旧NISA".into()],
            ..Default::default()
        });
        let apply = || {
            crate::ui::search_controls::retain_accounts(
                search,
                |s| &mut s.accounts,
                &options().unwrap(),
            );
        };
        apply();
        assert_eq!(search.get_untracked().accounts, ["特定", "一般"]);
        holdings
            .data_ops
            .update(|ops| ops.begin_fetch(BalanceKind::Stock));
        assert!(options().is_none());
        set_stock("特定");
        holdings
            .data_ops
            .update(|ops| ops.end_fetch(BalanceKind::Stock, ops.list_rev));
        apply();
        assert_eq!(search.get_untracked().accounts, ["特定"]);
    });
}

#[test]
fn invalidating_one_balance_keeps_the_other_and_expires_late_responses() {
    let _ = any_spawner::Executor::init_futures_executor();
    Owner::new().with(|| {
        let session = SessionStore::new();
        let state = super::use_asset_balance_state(session, BalancePage::Assets).holdings;
        let generation = session.generation.get_untracked();
        state.balances.set(Some((generation, Err(String::new()))));
        state.funds.set(Some((generation, Err(String::new()))));
        state.dividends.update(|maps| {
            maps.per_share.insert("9904".to_string(), 50.0);
        });
        state.data_ops.update(|ops| {
            ops.begin_fetch(BalanceKind::Stock);
            ops.begin_fetch(BalanceKind::Fund);
            ops.next_poll_rev();
        });
        let before = state.data_ops.get_untracked();
        state.invalidate_stocks();
        assert!(state.balances.get_untracked().is_none());
        assert!(state.dividends.get_untracked().per_share.is_empty());
        assert!(state.funds.get_untracked().is_some());
        state.data_ops.with_untracked(|ops| {
            assert!(!ops.is_current(BalanceKind::Stock, before.list_rev));
            assert!(!ops.is_current_poll(before.poll_rev));
            assert!(ops.is_current(BalanceKind::Fund, before.fund_list_rev));
        });
        state.balances.set(Some((generation, Err(String::new()))));
        state.invalidate_funds();
        assert!(state.balances.get_untracked().is_some());
        assert!(state.funds.get_untracked().is_none());
        assert!(
            !state
                .data_ops
                .with_untracked(|ops| ops.is_current(BalanceKind::Fund, before.fund_list_rev))
        );
    });
}
