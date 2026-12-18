mod band;

use super::ReceiptRow;
use crate::api::ApiClient;
use crate::api::dto::AssetBalance;
use crate::features::asset_balance;
use crate::features::dividend_per_share;
use crate::features::receipts::model::DividendTotals;
use crate::session::{Generation, SessionStore};
use crate::support::list_search;
use crate::support::list_search::group_key;
use crate::ui::labels;
use crate::ui::summary::SummaryBand;
use leptos::prelude::*;
use shared::normalize::normalize_security_code;

pub(crate) use band::filtered_band_values;
#[cfg(test)]
pub(crate) use band::{dividend_rate, investment_amount, per_share_display};

pub(crate) fn search_security_code(rows: &[ReceiptRow], query: &str) -> String {
    let code =
        group_key::derive_security_code_from_query(query, rows, |row| row.code(), |row| row.name());
    if list_search::is_searchable_code(&code) {
        code
    } else {
        String::new()
    }
}

/// 非同期応答の後着で表示が巻き戻らないよう、銘柄切替ごとのリビジョンを持つ
#[derive(Clone, Copy)]
pub(crate) struct DividendInfoStore {
    session: SessionStore,
    current: RwSignal<Option<(Generation, String)>>,
    code_revision: RwSignal<u64>,
    balance_revision: RwSignal<u64>,
    asset_balance: RwSignal<Option<AssetBalance>>,
    per_share: RwSignal<Option<f64>>,
    per_share_loading: RwSignal<bool>,
}

impl DividendInfoStore {
    pub fn new(session: SessionStore) -> Self {
        Self {
            session,
            current: RwSignal::new(None),
            code_revision: RwSignal::new(0),
            balance_revision: RwSignal::new(0),
            asset_balance: RwSignal::new(None),
            per_share: RwSignal::new(None),
            per_share_loading: RwSignal::new(false),
        }
    }

    pub fn set_code(&self, generation: Generation, authenticated: bool, raw_code: &str) {
        let code = normalize_security_code(raw_code);
        let next =
            (authenticated && list_search::is_searchable_code(&code)).then_some((generation, code));
        if self.current.get_untracked() == next {
            return;
        }
        self.code_revision.update(|revision| *revision += 1);
        self.current.set(next.clone());
        self.asset_balance.set(None);
        self.per_share.set(None);
        self.per_share_loading.set(false);
        let Some((generation, code)) = next else {
            return;
        };

        self.refresh_balance();
        let revision = self.code_revision.get_untracked();
        let store = *self;
        leptos::task::spawn_local(async move {
            store.poll_dividend(generation, revision, code).await;
        });
    }

    /// 保有状況だけを再取得する。配当ポーリングは継続させるため code_revision は据え置く
    pub fn refresh_balance(&self) {
        let Some((generation, code)) = self.current.get_untracked() else {
            return;
        };
        if !self.session.is_current(generation) {
            return;
        }
        self.balance_revision.update(|revision| *revision += 1);
        let revision = self.balance_revision.get_untracked();
        let store = *self;
        leptos::task::spawn_local(async move {
            let client = ApiClient::read_client();
            if let Ok(rows) = asset_balance::fetch_single_asset_balance(&client, &code).await
                && store.is_balance_active(generation, revision, &code)
            {
                store
                    .asset_balance
                    .set(asset_balance::find_by_code(&rows, &code).cloned());
            }
        });
    }

    fn is_current_code(&self, generation: Generation, code: &str) -> bool {
        self.session.is_current(generation)
            && self
                .current
                .get_untracked()
                .is_some_and(|(g, c)| g == generation && c == code)
    }

    fn is_balance_active(&self, generation: Generation, revision: u64, code: &str) -> bool {
        self.balance_revision.get_untracked() == revision && self.is_current_code(generation, code)
    }

    fn is_poll_active(&self, generation: Generation, revision: u64, code: &str) -> bool {
        self.code_revision.get_untracked() == revision && self.is_current_code(generation, code)
    }

    /// pending（バックエンド処理待ち）と通信失敗は別カウンタで打ち切る
    async fn poll_dividend(&self, generation: Generation, revision: u64, code: String) {
        let codes = vec![code.clone()];
        let mut budget = dividend_per_share::DividendPollBudget::new(codes.len());
        loop {
            if !self.is_poll_active(generation, revision, &code) {
                return;
            }
            self.per_share_loading.set(true);
            if let Ok(batch) = dividend_per_share::fetch_dividend_batch(
                &codes,
                dividend_per_share::post_dividend_batch,
            )
            .await
            {
                let (maps, has_pending) = dividend_per_share::dividend_maps_from_batch(&batch);
                if !self.is_poll_active(generation, revision, &code) {
                    return;
                }
                self.per_share.set(maps.per_share.get(&code).copied());
                self.per_share_loading.set(false);
                if budget.finish_batch(has_pending) {
                    return;
                }
            } else {
                if !self.is_poll_active(generation, revision, &code) {
                    return;
                }
                self.per_share_loading.set(false);
                if budget.finish_network_error() {
                    return;
                }
            }
            dividend_per_share::wait_dividend_retry().await;
        }
    }
}

#[component]
pub(crate) fn DividendSummarySection(
    store: DividendInfoStore,
    totals: DividendTotals,
    #[prop(optional, into)] period: String,
) -> impl IntoView {
    let band = move || {
        filtered_band_values(
            &totals,
            store.asset_balance.get().as_ref(),
            store.per_share.get(),
            store.per_share_loading.get(),
        )
    };
    view! {
        <section
            data-testid="receipt-summary-strip"
            role="region"
            aria-label=labels::SUMMARY
            class="summary-band"
        >
            {move || {
                let band = band();
                view! {
                    <SummaryBand
                        primary_label=band.primary_label
                        primary_value=band.primary_value
                        primary_negative=band.primary_negative
                        primary_positive=band.primary_positive
                        primary_sub=period.clone()
                        primary_note=band.primary_note
                        primary_note_negative=band.primary_note_negative
                        primary_note_positive=band.primary_note_positive
                        pc_items=band.pc_items
                        breakdown=band.breakdown
                        testid_band="kpi-grid"
                    />
                }
            }}
        </section>
    }
}

#[cfg(test)]
mod tests;
