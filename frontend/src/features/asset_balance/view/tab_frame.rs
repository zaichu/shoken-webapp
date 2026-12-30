use super::main_content::EmptyFilteredSearch;
use super::total::AssetTotal;
use crate::features::asset_balance::fund::AssetSearch;
use crate::ui::empty_state::CsvEmptyState;
use crate::ui::labels;
use crate::ui::page_skeleton::SkeletonSearch;
use leptos::prelude::*;

/// 3つのタブで共通の枠。検索欄(children)・表と一覧・該当なしの表示を並べる
#[component]
pub(super) fn AssetTabFrame(
    section_id: &'static str,
    /// 保有が1件も無い。絞り込みで消えたときは `no_match` で受け取る
    empty: bool,
    /// 条件に合う行の合計。1件も無ければ None
    total: Memo<Option<AssetTotal>>,
    #[prop(into)] table: ViewFn,
    #[prop(into)] list: ViewFn,
    search: RwSignal<AssetSearch>,
    no_match: Signal<bool>,
    children: Children,
) -> impl IntoView {
    let desktop = crate::ui::list_row::use_table_layout();
    view! {
        {empty.then(|| view! {
            <div class="hidden lg:flex">{super::search_bar::composition_link("asset-composition-link-pc")}</div>
            <CsvEmptyState title=labels::ASSET_EMPTY_TITLE description=labels::CSV_EMPTY_DESCRIPTION />
        })}
        <section id=section_id>
            {(!empty).then(|| view! {
                <SkeletonSearch>{children()}</SkeletonSearch>
                <Show when=move || !no_match.get() fallback=move || view! { <EmptyFilteredSearch search=search /> }>
                    <div class="asset-list-surface">
                        {move || total.with(|total| total.as_ref().map(|total| total.view(desktop.get())))}
                        <div>{
                            let table = table.clone();
                            let list = list.clone();
                            move || if desktop.get() { table.run() } else { list.run() }
                        }</div>
                    </div>
                </Show>
            })}
        </section>
    }
    .into_any()
}
