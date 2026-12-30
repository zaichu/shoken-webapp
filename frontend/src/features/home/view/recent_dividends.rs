use super::super::store::{self, Fetched, HomeOverviewData};
use crate::api::dto::Dividend;
use crate::features::receipts::{self, ReceiptsTab};
use crate::session;
use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::detail_dialog::DetailDialog;
use crate::ui::empty_state::EmptyState;
use crate::ui::home::{HomeCardError, HomeCardHead, HomeCardSkeleton, HomeListCard};
use crate::ui::labels;
use crate::ui::list_row::{self, ListRowButtonWithoutSecondary};
use leptos::prelude::*;
use shared::value::RecordId;

#[component]
fn HomeDividendRow(
    row: Dividend,
    year: i32,
    selected: RwSignal<Option<RecordId>>,
) -> impl IntoView {
    let tab = ReceiptsTab::Dividend;
    let card = receipts::cards::card_for(tab, &row);
    let (net_for_row, net_tone) = receipts::cards::compact_value(&card.details, labels::AFTER_TAX);
    let (dialog_left, dialog_right) = receipts::cards::receipt_detail_cells(tab, &card);
    let row_code = (!row.security_code.is_empty()).then(|| row.security_code.clone());
    let row_name = row.security_name.clone();
    let date_for_meta = shared::format::format_date_in_year(&row.settlement_date, year);
    let account_for_meta = card.account.clone();
    let id = row.id;
    let dialog_id = id.clone();
    view! {
        <li class="list-row-item" data-testid="home-dividend-row">
            <ListRowButtonWithoutSecondary
                testid="home-dividend-button"
                on_click=move |_| selected.set(Some(id.clone()))
                name=list_row::security_name(row_code, row_name)
                primary=move || view! {
                    <Amount
                        kind=AmountKind::Delta
                        text=net_for_row.clone()
                        tone=net_tone
                    />
                }
                meta=move || view! {
                    {date_for_meta.clone()}
                    {" · "}
                    <AccountBadge label=account_for_meta.clone() />
                }
            />
            <Show when=move || selected.with(|id| id.as_ref() == Some(&dialog_id))>
                <DetailDialog
                    name=row.security_name.clone()
                    code=row.security_code.clone()
                    product=row.product.clone()
                    account=card.account.clone()
                    left=dialog_left.clone()
                    right=dialog_right.clone()
                    on_close=move || selected.set(None)
                    testid="home-dividend-dialog"
                />
            </Show>
        </li>
    }
}

#[component]
pub(super) fn RecentDividendsCard(data: HomeOverviewData) -> impl IntoView {
    let session = session::use_session();
    let selected = RwSignal::new(None);
    let card = Memo::new(move |_| {
        let generation = session.generation.get();
        store::current_summary(data.recent, generation)
    });
    Effect::watch(
        move || session.generation.get(),
        move |_, _, _| selected.set(None),
        false,
    );
    view! {
        <HomeListCard testid="home-recent-card">
            <HomeCardHead
                title=labels::HOME_RECENT_DIVIDENDS_NET
                href="/receipts?tab=dividend"
                link_label=labels::HOME_RECEIPTS_LINK
                on_open=receipts::reset_search()
            />
            {move || match card.get() {
                None => view! { <HomeCardSkeleton /> }.into_any(),
                Some(Fetched::Failed) => view! { <HomeCardError message=labels::HOME_RECENT_FETCH_FAILED.to_string() /> }.into_any(),
                Some(Fetched::Loaded(rows)) if rows.is_empty() => {
                    view! { <EmptyState title=labels::HOME_NO_RECENT /> }
                        .into_any()
                }
                Some(Fetched::Loaded(rows)) => view! {
                    <ul class="asset-compact-list" data-testid="home-recent-list">
                        {rows
                            .iter()
                            .cloned()
                            .map(|row| view! { <HomeDividendRow row=row year=data.dividend_year.get() selected /> })
                            .collect_view()}
                    </ul>
                }
                    .into_any(),
            }}
        </HomeListCard>
    }
}
