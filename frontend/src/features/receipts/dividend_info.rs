use super::ReceiptRow;
use crate::api::ApiClient;
use crate::api::dto::AssetBalance;
use crate::features::asset_balance;
use crate::features::dividend_per_share;
use crate::features::receipts::model::DividendTotals;
use crate::features::receipts::view::summary as receipt_summary;
use crate::session::{Generation, SessionStore};
use crate::settings;
use crate::support::list_search;
use crate::support::list_search::group_key;
use crate::ui::format;
use crate::ui::labels;
use crate::ui::summary::{SummaryBand, SummaryBreakdownEntry, SummarySubItem, SummaryTone};
use leptos::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use shared::format::{format_currency, format_number};
use shared::normalize::normalize_security_code;

pub(crate) fn search_security_code(rows: &[ReceiptRow], query: &str) -> String {
    let code =
        group_key::derive_security_code_from_query(query, rows, |row| row.code(), |row| row.name());
    if list_search::is_searchable_code(&code) {
        code
    } else {
        String::new()
    }
}

fn investment_amount(asset: &AssetBalance) -> f64 {
    asset.average_purchase_price.to_f64().unwrap_or(0.0) * asset.shares.to_f64().unwrap_or(0.0)
}

fn dividend_rate(amount: f64, investment: f64) -> f64 {
    if investment > 0.0 && amount > 0.0 {
        amount / investment * 100.0
    } else {
        0.0
    }
}

fn per_share_display(per_share: Option<f64>, loading: bool) -> String {
    if loading {
        labels::CSV_MANAGE_FETCH_RUNNING.to_string()
    } else {
        per_share.map_or_else(
            || labels::MISSING.to_string(),
            |value| {
                // 1株配当は列ごとに桁をそろえる決まり(整数のみなら0桁、最大2桁)
                let decimals = format::unit_price_decimals(std::iter::once(value));
                format::format_unit_price(value, decimals)
            },
        )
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

fn format_primary_signed(value: Decimal) -> String {
    let (negative, positive) = receipt_summary::value_signs(value);
    let signed = settings::format_amount(value);
    let body = signed.strip_prefix('-').unwrap_or(&signed);
    if negative {
        format!("-{body}")
    } else if positive {
        format!("+{body}")
    } else {
        body.to_string()
    }
}

fn rate_parts(rate: f64) -> (String, bool, bool) {
    if rate == 0.0 {
        (String::new(), false, false)
    } else {
        (
            format::format_percentage_value(rate),
            rate.is_sign_negative(),
            rate.is_sign_positive(),
        )
    }
}

pub(crate) struct FilteredBand {
    pub primary_label: String,
    pub primary_value: String,
    pub primary_negative: bool,
    pub primary_positive: bool,
    pub primary_note: String,
    pub primary_note_negative: bool,
    pub primary_note_positive: bool,
    pub pc_items: Vec<SummarySubItem>,
    pub breakdown: Vec<SummaryBreakdownEntry>,
}

pub(crate) fn filtered_band_values(
    totals: &DividendTotals,
    asset: Option<&AssetBalance>,
    per_share: Option<f64>,
    per_share_loading: bool,
) -> FilteredBand {
    let investment = asset.map_or(0.0, investment_amount);
    let gross = totals.total_dividends_before_tax.to_f64().unwrap_or(0.0);
    let net = totals.total_net_amount_received.to_f64().unwrap_or(0.0);
    let (gross_text, gross_negative, gross_positive, gross_tone) =
        receipt_summary::band_value(labels::DIVIDEND_AMOUNT, totals.total_dividends_before_tax);
    let (tax_text, tax_negative, tax_positive, tax_tone) =
        receipt_summary::band_value(labels::TAX, totals.total_taxes);
    let (gross_rate, gross_rate_negative, gross_rate_positive) =
        rate_parts(dividend_rate(gross, investment));
    let (net_rate, net_rate_negative, net_rate_positive) =
        rate_parts(dividend_rate(net, investment));
    let average_price_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| format_currency(a.average_purchase_price),
    );
    let shares_text = asset.map_or_else(
        || labels::MISSING.to_string(),
        |a| format_number(a.shares, 2),
    );
    let per_share_text = per_share_display(per_share, per_share_loading);
    let (primary_negative, primary_positive) =
        receipt_summary::value_signs(totals.total_net_amount_received);
    let to_sub = |(label, value, note, note_negative, note_positive, tone): (
        &str,
        String,
        String,
        bool,
        bool,
        SummaryTone,
    )| {
        SummarySubItem {
            label: label.to_string(),
            value,
            note,
            tone,
            note_negative,
            note_positive,
            extra_class: String::new(),
        }
    };
    let to_breakdown =
        |(label, value, negative, positive, rate, rate_negative, rate_positive): (
            &str,
            String,
            bool,
            bool,
            String,
            bool,
            bool,
        )| {
            SummaryBreakdownEntry {
                label: label.to_string(),
                value,
                negative,
                positive,
                rate,
                rate_negative,
                rate_positive,
            }
        };
    let pc_items = vec![
        to_sub((
            receipt_summary::breakdown_label(labels::DIVIDEND_AMOUNT),
            gross_text.clone(),
            gross_rate.clone(),
            gross_rate_negative,
            gross_rate_positive,
            gross_tone,
        )),
        to_sub((
            receipt_summary::breakdown_label(labels::TAX),
            tax_text.clone(),
            String::new(),
            false,
            false,
            tax_tone,
        )),
        to_sub((
            labels::AVERAGE_PRICE,
            average_price_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
        to_sub((
            labels::QUANTITY,
            shares_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
        to_sub((
            labels::PER_SHARE_DIVIDEND,
            per_share_text.clone(),
            String::new(),
            false,
            false,
            SummaryTone::Neutral,
        )),
    ];
    let breakdown = vec![
        to_breakdown((
            receipt_summary::breakdown_label(labels::DIVIDEND_AMOUNT),
            gross_text,
            gross_negative,
            gross_positive,
            gross_rate,
            gross_rate_negative,
            gross_rate_positive,
        )),
        to_breakdown((
            receipt_summary::breakdown_label(labels::TAX),
            tax_text,
            tax_negative,
            tax_positive,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::AVERAGE_PRICE,
            average_price_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::QUANTITY,
            shares_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
        to_breakdown((
            labels::PER_SHARE_DIVIDEND,
            per_share_text,
            false,
            false,
            String::new(),
            false,
            false,
        )),
    ];
    FilteredBand {
        primary_label: labels::RECEIVED_DIVIDEND_AFTER_TAX.to_string(),
        primary_value: format_primary_signed(totals.total_net_amount_received),
        primary_negative,
        primary_positive,
        primary_note: net_rate,
        primary_note_negative: net_rate_negative,
        primary_note_positive: net_rate_positive,
        pc_items,
        breakdown,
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
