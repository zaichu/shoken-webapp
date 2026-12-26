use super::main_content::EmptyFilteredSearch;
use super::summary::{AssetSummaryBand, SummaryTag};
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
    full: ValuationTotals,
    tags: Memo<Vec<SummaryTag>>,
    pending: Memo<bool>,
    #[prop(into)] table: ViewFn,
    #[prop(into)] list: ViewFn,
    search: RwSignal<AssetSearch>,
    no_match: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let max_digits = crate::ui::summary::amount_digits(
        [
            full.market,
            Some(full.purchase),
            full.profit,
            full.daily_change,
        ]
        .into_iter()
        .flatten(),
    );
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
                                totals=totals max_digits=max_digits
                                tags=current_tags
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
