use crate::services::csv::util::CsvRowView;
use shared::csv_columns;
use shared::value::Account;

/// 保有銘柄 CSV に混ざる「特定口座合計」などの口座集計行かどうか
///
/// 先頭フィールド（銘柄コード）が空の行かつ「口座合計」を含む行のみ集計行とする。
/// 銘柄名に「口座合計」を含む銘柄を誤判定しないよう、先頭が空であることを条件とする。
pub(crate) fn is_account_summary_row(row: &CsvRowView<'_>) -> bool {
    row.cell(csv_columns::SECURITY_CODE).trim().is_empty()
        && row.values().any(|value| value.contains("口座合計"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// 保有行
    Holding,
    /// 「○○口座合計」の口座区切り行
    Separator,
    /// 「■口座名」のセクション見出し
    Heading,
    /// 口座ごとに繰り返される列見出し
    Structural,
}

pub(crate) fn classify_row(row: &CsvRowView<'_>) -> RowKind {
    let code = row.cell(csv_columns::SECURITY_CODE);
    if code.is_empty() {
        let quantity = row.cell("保有数量[株]");
        if !quantity.is_empty() && !quantity.starts_with('■') && !quantity.contains("口座合計")
        {
            return RowKind::Holding;
        }
    }
    // ■始まり銘柄名の保有行を欠落させないため、コード空の独立行のみ全列から見出しを探す
    if code.trim().starts_with('■')
        || (code.trim().is_empty() && row.values().any(|value| value.trim().starts_with('■')))
    {
        RowKind::Heading
    } else if code == csv_columns::SECURITY_CODE {
        RowKind::Structural
    } else if is_account_summary_row(row) {
        RowKind::Separator
    } else {
        RowKind::Holding
    }
}

/// 「○○口座合計」の区切り行から口座名を取り出す。名前が取れない区切りは None
fn separator_account_name(row: &CsvRowView<'_>) -> Option<Account> {
    let raw = row.values().find(|value| value.contains("口座合計"))?;
    let name = raw
        .strip_suffix("口座合計")
        .or_else(|| raw.strip_suffix("合計"))
        .unwrap_or(raw)
        .trim();
    Account::try_from(name).ok()
}

/// 「■○○口座」のセクション見出しから口座名を取り出す。口座見出し以外は None
fn heading_account_name(row: &CsvRowView<'_>) -> Option<Account> {
    let raw = row.values().find_map(|value| {
        let trimmed = value.trim();
        trimmed.strip_prefix('■').map(str::trim)
    })?;
    let name = raw.strip_suffix("口座")?.trim();
    Account::try_from(name).ok()
}

/// 各行に口座を付ける。区切りが無い・区切りより前の行は口座を持たない(推測しない)
///
/// 実際の証券会社 CSV は「■口座名」見出し → 列見出し → 保有行 → 「口座合計」集計行の
/// ブロック構造なので、見出し・区切りのどちらが出てもその口座名を後続の保有行へ付ける。
pub(crate) fn assign_row_accounts(rows: &[CsvRowView<'_>]) -> Vec<Option<Account>> {
    let kinds: Vec<RowKind> = rows.iter().map(classify_row).collect();
    let mut cursor = AccountCursor::default();
    let mut accounts: Vec<Option<Account>> = vec![None; rows.len()];
    for (index, row) in rows.iter().enumerate() {
        match kinds[index] {
            RowKind::Heading => cursor.apply_heading(row),
            RowKind::Separator => {
                apply_separator(&mut accounts, &kinds, &mut cursor, rows[index], index);
            }
            RowKind::Structural => {}
            RowKind::Holding => accounts[index] = cursor.holding_account(),
        }
    }
    accounts
}

#[derive(Default)]
struct AccountCursor {
    current: Option<Account>,
}

impl AccountCursor {
    fn apply_heading(&mut self, row: &CsvRowView<'_>) {
        self.current = heading_account_name(row);
    }

    fn holding_account(&self) -> Option<Account> {
        self.current.clone()
    }
}

/// 区切り行を現在口座へ反映する。末尾の区切りは直前の未割当の保有行を閉じる集計行と
/// みなし、後続ブロック(■見出し・保有行)が続く区切りは前後どちらの区切りか分からない
/// ため直前の行にはさかのぼって付けない
fn apply_separator(
    accounts: &mut [Option<Account>],
    kinds: &[RowKind],
    cursor: &mut AccountCursor,
    row: CsvRowView<'_>,
    index: usize,
) {
    let name = separator_account_name(&row);
    if is_trailing_summary(kinds, index)
        && let Some(name) = &name
    {
        backfill_unassigned_holdings(accounts, kinds, index, name);
    }
    cursor.current = name;
}

fn is_trailing_summary(kinds: &[RowKind], index: usize) -> bool {
    matches!(kinds.get(index + 1), None | Some(RowKind::Structural))
}

fn backfill_unassigned_holdings(
    accounts: &mut [Option<Account>],
    kinds: &[RowKind],
    separator_index: usize,
    name: &Account,
) {
    for i in (0..separator_index).rev() {
        if kinds[i] != RowKind::Holding || accounts[i].is_some() {
            break;
        }
        accounts[i] = Some(name.clone());
    }
}
