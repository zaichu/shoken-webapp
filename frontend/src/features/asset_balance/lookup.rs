use crate::api::ApiError;
use crate::api::dto::AssetBalance;
use crate::features::asset_balance::model;
use crate::session::Generation;
use crate::support::pagination;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct AssetBalanceLookupStore {
    generation: Option<Generation>,
    entries: HashMap<String, Vec<AssetBalance>>,
}

impl AssetBalanceLookupStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn seed(&mut self, generation: Generation, rows: &[AssetBalance]) {
        if self.generation != Some(generation) {
            self.entries.clear();
            self.generation = Some(generation);
        }
        for row in rows {
            let code = model::normalize_security_code(row.security_code.as_str());
            if code.is_empty() {
                continue;
            }
            let entries = self.entries.entry(code).or_default();
            // 同一銘柄コードでも口座違いの別行があり得るため、レコード ID で差し替える
            match entries.iter_mut().find(|entry| entry.id == row.id) {
                Some(entry) => *entry = row.clone(),
                None => entries.push(row.clone()),
            }
        }
    }

    /// 一覧の保存済み行と同じレコードを返す。
    /// 同一銘柄コードの口座別行を混同しないよう id で照合する
    pub fn get(&self, generation: Generation, row: &AssetBalance) -> Option<&AssetBalance> {
        if self.generation != Some(generation) {
            return None;
        }
        let normalized = model::normalize_security_code(row.security_code.as_str());
        if normalized.is_empty() {
            return None;
        }
        self.entries
            .get(&normalized)
            .and_then(|rows| rows.iter().find(|entry| entry.id == row.id))
    }

    pub fn clear_if_stale(&mut self, generation: Generation) {
        if self.generation != Some(generation) {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.generation = None;
    }
}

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

#[cfg(test)]
mod tests;
