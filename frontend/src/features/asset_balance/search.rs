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
        year_search: false,
        year_month_search: false,
        date_search: false,
        date_range_search: false,
        amount_fields: None,
    }
}

/// テキストの部分一致と、口座の選択条件で絞る。口座選択中は口座なしの行を除く
pub fn filter_asset_balances<'a>(
    data: &'a [AssetBalanceRow],
    search: &AssetSearch,
) -> Vec<&'a AssetBalanceRow> {
    let filtered =
        list_search::filter_by_config(data, &search.text, &asset_balance_filter_config());
    if search.accounts.is_empty() {
        return filtered;
    }
    filtered
        .into_iter()
        .filter(|row| {
            row.account
                .as_ref()
                .map(shared::value::Account::as_str)
                .is_some_and(|account| search.accounts.iter().any(|a| a == account))
        })
        .collect()
}

/// 行に出ている口座の選択肢(重複なし・出現順)
pub fn stock_accounts(data: &[AssetBalanceRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in data {
        if let Some(account) = row.account.as_ref().map(shared::value::Account::as_str)
            && !out.iter().any(|a| a == account)
        {
            out.push(account.to_string());
        }
    }
    out
}

/// 株と投信で表記が違う口座を選択肢の表示名で1つにまとめる
pub(crate) fn all_account_options<'a>(accounts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for account in accounts {
        let display = crate::ui::badge::account_display_name(account).to_string();
        if !out.iter().any(|item| item == &display) {
            out.push(display);
        }
    }
    out
}

/// 表記違いの口座も選択肢の表示名で比べる
pub(crate) fn all_account_matches(account: Option<&str>, selected: &[String]) -> bool {
    account.is_some_and(|account| {
        let display = crate::ui::badge::account_display_name(account);
        selected.iter().any(|item| item == display)
    })
}

#[cfg(test)]
mod tests;
