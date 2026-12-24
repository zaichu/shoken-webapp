use crate::api::ApiError;
use crate::api::dto::AssetBalance;
use crate::features::asset_balance::model;
use crate::support::pagination;

pub(crate) async fn fetch_balances_by_code(code: &str) -> Result<Vec<AssetBalance>, ApiError> {
    let page = pagination::fetch_all_pages_filtered::<AssetBalance>(
        &[("security_code", code)],
        pagination::LIST_MAX_PAGES,
        false,
    )
    .await?;
    if page.truncated {
        return Ok(Vec::new());
    }
    Ok(page
        .rows
        .into_iter()
        .filter(|row| model::normalize_security_code(row.security_code.as_str()) == code)
        .collect())
}
