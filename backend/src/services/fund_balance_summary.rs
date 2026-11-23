use crate::db::{Bind, Tx};
use crate::errors::ApiError;
use crate::models::fund_balance::FundBalanceSummary;
use crate::services::domain::search::Search;
use crate::services::domain::search_filters::SearchFilter;
use crate::services::fund_balance::FundBalanceDomain;
use shared::domain::FundNavStatus;
use shared::value::UserId;
use time::OffsetDateTime;

// 評価額・評価損益はビューの値(共有値が採れた行は共有値で再計算済み)を合計する。
// 前日比合計は「最新」の行だけを保有口数で重み付けして円換算する。
// 更新待ち・前日比なしの行は合計に入れず、件数を latest_nav_count / pending_nav_count で返す
const SUMMARY_SQL: &str = "SELECT COALESCE(SUM(market_value), 0) AS total_market_value, \
     COALESCE(SUM(total_purchase_amount), 0) AS total_purchase_amount, \
     COALESCE(SUM(shares * base_price_day_change / 10000) \
         FILTER (WHERE nav_is_latest AND base_price_day_change IS NOT NULL), 0) \
         AS total_daily_change, \
     COUNT(*) FILTER (WHERE nav_is_latest AND base_price_day_change IS NOT NULL) \
         AS latest_nav_count, \
     COUNT(*) FILTER (WHERE NOT nav_is_latest) AS pending_nav_count \
     FROM fund_balances_view";

// 基準価額の自動更新(共有値)の状態。保有ファンドのうち協会コードが引けるものだけを対象にする。
// 共有値の取得はユーザー全体で行うため、検索条件には依存しない
// 失敗理由は同じ結合の直近失敗から選ぶ(失敗なしのときは NULL)
const NAV_STATUS_SQL: &str = "SELECT MAX(fp.updated_at) AS updated_at, \
     COUNT(DISTINCT fc.association_fund_cd) \
         FILTER (WHERE fp.nav IS NOT NULL AND fp.fetch_error IS NULL) AS fetched_count, \
     COUNT(DISTINCT fc.association_fund_cd) \
         FILTER (WHERE fp.fetch_error IS NOT NULL) AS failed_count, \
     COUNT(DISTINCT fb.normalized_fund_name) AS fund_count, \
     COUNT(DISTINCT fc.association_fund_cd) \
         FILTER (WHERE fc.association_fund_cd IS NOT NULL) AS auto_update_target_count, \
     (ARRAY_AGG(fp.fetch_error ORDER BY fp.fetch_failed_at DESC NULLS LAST) \
          FILTER (WHERE fp.fetch_error IS NOT NULL))[1] AS failure_reason \
     FROM fund_balances fb \
     LEFT JOIN fund_codes fc ON fc.normalized_name = fb.normalized_fund_name \
     LEFT JOIN fund_prices fp ON fp.association_fund_cd = fc.association_fund_cd \
     WHERE fb.user_id = $1";

/// 自動更新の状態の集計行
struct NavStatusRow {
    updated_at: Option<OffsetDateTime>,
    fetched_count: i64,
    failed_count: i64,
    fund_count: i64,
    auto_update_target_count: i64,
    failure_reason: Option<String>,
}

impl crate::db::FromRow for NavStatusRow {
    fn from_row(row: &crate::db::Row) -> Result<Self, crate::db::DbError> {
        Ok(Self {
            updated_at: row.try_get("updated_at")?,
            fetched_count: row.try_get("fetched_count")?,
            failed_count: row.try_get("failed_count")?,
            fund_count: row.try_get("fund_count")?,
            auto_update_target_count: row.try_get("auto_update_target_count")?,
            failure_reason: row.try_get("failure_reason")?,
        })
    }
}

/// 基準価額の自動更新の状態を返す。取得できた/失敗した件数と、直近の失敗理由を出す
async fn fetch_nav_status(tx: &mut Tx, user_id: UserId) -> Result<FundNavStatus, ApiError> {
    let row = crate::db::query(NAV_STATUS_SQL, vec![Bind::from(user_id)])
        .fetch_one::<NavStatusRow, _>(&mut *tx)
        .await?;
    Ok(FundNavStatus {
        updated_at: row.updated_at.map(jst_minute),
        fetched_count: row.fetched_count,
        failed_count: row.failed_count,
        fund_count: row.fund_count,
        auto_update_target_count: row.auto_update_target_count,
        failure_reason: row.failure_reason,
    })
}

/// 基準価額の自動更新の時刻(JST)を "YYYY-MM-DD HH:MM" にする
pub(crate) fn jst_minute(value: OffsetDateTime) -> String {
    (value + time::Duration::hours(9))
        .format(time::macros::format_description!(
            "[year]-[month]-[day] [hour]:[minute]"
        ))
        .unwrap_or_default()
}

pub(crate) async fn fetch_summary(
    tx: &mut Tx,
    user_id: UserId,
    filter: &SearchFilter,
) -> Result<FundBalanceSummary, ApiError> {
    let mut summary = FundBalanceDomain::filtered_query(SUMMARY_SQL, user_id, filter)
        .build_query_as::<FundBalanceSummary>()
        .fetch_one(&mut *tx)
        .await?;
    // 自動更新の状況は検索条件に依らないので別のクエリで取る
    summary.nav_status = fetch_nav_status(tx, user_id).await?;
    Ok(summary)
}
