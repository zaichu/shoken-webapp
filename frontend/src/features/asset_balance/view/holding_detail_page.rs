use super::use_asset_balance_state;
use crate::app::CurrentPath;
use crate::features::asset_balance::holdings;
use crate::features::asset_balance::store;
use crate::session;
use crate::ui::asset_balance::AssetPageError;
use crate::ui::empty_state::EmptyPanel;
use crate::ui::labels;
use crate::ui::page_frame::PageFrame;
use crate::ui::state::{ListLoadError, ListSkeleton, ListSkeletonVariant};
use leptos::prelude::*;

/// 旧 `/assetbalance/holdings/:id` は銘柄画面(`/search?code=`)へ置き換える。
/// 保存済み行の ID から銘柄コードを引いて同じ銘柄の画面を開く
#[component]
pub fn AssetBalanceHoldingPage(id: String) -> impl IntoView {
    let session = session::use_session();
    let state = use_asset_balance_state(session);
    state.refresh_stocks(session);
    // 行が見つかれば銘柄画面へ置き換える(履歴は残さない)。描画の副作用で1度だけ行う
    let redirected = std::cell::Cell::new(false);
    let redirect_to_search = move |code: &str| {
        if redirected.get() {
            return;
        }
        redirected.set(true);
        state.skip_next_stock_refresh();
        let path = holdings::holding_stock_href(code);
        if let Some(window) = web_sys::window()
            && let Ok(history) = window.history()
        {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
        }
        if let Some(current) = use_context::<CurrentPath>() {
            current.0.set(path);
        }
    };
    view! {
        <PageFrame
            title=labels::ASSET_HOLDING_DETAIL_TITLE
            back_href="/assetbalance"
            back_label=labels::ASSET_BALANCE_BACK
        >
            <div class="flex flex-1 flex-col">
                {move || {
                    state
                        .data_ops
                        .with(|ops| ops.refresh_error.clone())
                        .map(|message| {
                            view! { <AssetPageError message=message /> }
                        })
                }}
                {move || {
                    let generation = session.generation.get();
                    let list_error = state.balances.with(|slot| store::list_error(generation, slot));
                    let view = state
                        .balances
                        .with(|slot| store::csv::resolve_asset_balance(generation, slot));
                    if let Some(message) = list_error {
                        return view! {
                            <ListLoadError
                                message=message
                                on_retry=move || state.reload_stocks(session)
                            />
                        }
                            .into_any();
                    }
                    match view {
                        None => view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }.into_any(),
                        Some(view) => {
                            let found = view.rows.iter().find(|row| {
                                row.id.to_string() == id
                            });
                            let Some(row) = found else {
                                return view! {
                                    <EmptyPanel title=labels::ASSET_HOLDING_NOT_FOUND />
                                }
                                    .into_any();
                            };
                            let code = row.security_code.to_string();
                            redirect_to_search(&code);
                            view! { <ListSkeleton variant=ListSkeletonVariant::Cards /> }
                                .into_any()
                        }
                    }
                }}
            </div>
        </PageFrame>
    }
}
