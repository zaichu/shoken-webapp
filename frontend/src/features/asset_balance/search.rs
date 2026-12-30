use crate::features::asset_balance::csv::AssetBalanceRow;
use crate::features::asset_balance::fund::AssetSearch;
use crate::support::list_search;
use crate::support::list_search::FilterConfig;

fn asset_balance_filter_config() -> FilterConfig<AssetBalanceRow> {
    FilterConfig {
        string_fields: None,
        partial_string_fields: Some(vec![
            |row| row.security_code.as_str(),
            |row| row.security_name.as_str(),
            |row| {
                row.account
                    .as_ref()
                    .map_or("", shared::value::Account::as_str)
            },
        ]),
        date_field: None,
        date_matches: Vec::new(),
        amount_fields: None,
    }
}

/// テキストの部分一致と、口座の選択条件で絞る
pub fn filter_asset_balances<'a>(
    data: &'a [AssetBalanceRow],
    search: &AssetSearch,
) -> Vec<&'a AssetBalanceRow> {
    let filtered =
        list_search::filter_by_config(data, &search.text, &asset_balance_filter_config());
    filtered
        .into_iter()
        .filter(|row| {
            list_search::account_matches(
                row.account.as_ref().map(shared::value::Account::as_str),
                &search.accounts,
            )
        })
        .collect()
}

pub fn stock_accounts(data: &[AssetBalanceRow]) -> Vec<String> {
    list_search::account_options(data.iter().map(|row| {
        row.account
            .as_ref()
            .map_or("", shared::value::Account::as_str)
    }))
}

#[cfg(test)]
mod tests;
