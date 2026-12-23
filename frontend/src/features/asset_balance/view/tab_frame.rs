use super::main_content::EmptyFilteredSearch;
use super::summary::{AssetSummaryBand, SummaryTag};
use crate::features::asset_balance::format;
use crate::features::asset_balance::fund::AssetSearch;
use crate::features::asset_balance::model::ValuationTotals;
use crate::ui::asset_balance::AssetEmptyPanel;
use crate::ui::page_skeleton::{SkeletonSearch, SkeletonSummary};
use leptos::prelude::*;

/// 3つのタブで共通の枠。集計帯・検索欄(children)・表と一覧・該当なしの表示を並べる
#[component]
pub(super) fn AssetTabFrame(
    section_id: &'static str,
    /// 保有が1件も無い。絞り込みで消えたときは `no_match` で受け取る
    empty: bool,
    summary: Memo<ValuationTotals>,
    tags: Memo<Vec<SummaryTag>>,
    pending: Memo<bool>,
    #[prop(into)] table: ViewFn,
    #[prop(into)] list: ViewFn,
    search: RwSignal<AssetSearch>,
    no_match: Signal<bool>,
    children: Children,
) -> impl IntoView {
    view! {
        {empty.then(|| view! { <AssetEmptyPanel /> })}
        <section id=section_id>
            {move || {
                (!empty).then(|| {
                    let totals = summary.get();
                    let current_tags = tags.get();
                    let show_pending = pending.get();
                    view! {
                        <SkeletonSummary>
                            <AssetSummaryBand
                                market=totals.market.as_ref().map(format::dec_to_f64)
                                profit=totals.profit.as_ref().map(format::dec_to_f64)
                                profit_rate=totals.profit_rate()
                                daily_change=totals.daily_change.as_ref().map(format::dec_to_f64)
                                tags=current_tags
                                purchase=Some(format::dec_to_f64(&totals.purchase))
                                show_pending=show_pending
                            />
                        </SkeletonSummary>
                    }
                })
            }}
            {(!empty).then(|| view! {
                <SkeletonSearch>{children()}</SkeletonSearch>
                <div class="asset-list-surface">
                    <div class="hidden lg:block print:block">{move || table.run()}</div>
                    <div class="lg:hidden print:hidden">{move || list.run()}</div>
                </div>
                {move || no_match.get().then(|| view! { <EmptyFilteredSearch search=search /> })}
            })}
        </section>
    }
    .into_any()
}
