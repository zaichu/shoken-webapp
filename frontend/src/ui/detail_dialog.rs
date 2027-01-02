use crate::ui::amount::{Amount, AmountKind, CopyAmount};
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogShell;
use crate::ui::labels;
use crate::ui::security_link::{CopyableInstrumentName, SecurityCodeLink, SecurityLinkVariant};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;
use rust_decimal::Decimal;

#[derive(Clone, Debug, PartialEq)]
pub struct DetailCell {
    pub label: &'static str,
    pub prefix: &'static str,
    pub note: Option<String>,
    pub value: String,
    pub yen: Option<Decimal>,
    pub tone: SummaryTone,
    pub bold: bool,
    pub kind: AmountKind,
    pub sub: Option<DetailSub>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetailSub {
    pub label: &'static str,
    pub yen: Option<Decimal>,
    pub amount: ToneText,
    pub rate: Option<ToneText>,
}

pub type ToneText = (String, SummaryTone);

impl DetailCell {
    pub const fn plain(label: &'static str, value: String) -> Self {
        Self {
            label,
            prefix: "",
            note: None,
            value,
            yen: None,
            tone: SummaryTone::Neutral,
            bold: false,
            kind: AmountKind::Plain,
            sub: None,
        }
    }

    pub fn delta(label: &'static str, (value, tone): ToneText) -> Self {
        Self {
            tone,
            kind: AmountKind::delta(label, &value),
            ..Self::plain(label, value)
        }
    }

    pub fn with_yen(self, yen: Option<Decimal>) -> Self {
        Self { yen, ..self }
    }

    pub fn strong(self) -> Self {
        Self { bold: true, ..self }
    }

    pub fn with_sub(
        self,
        label: &'static str,
        yen: Option<Decimal>,
        amount: ToneText,
        rate: Option<ToneText>,
    ) -> Self {
        Self {
            sub: Some(DetailSub {
                label,
                yen,
                amount,
                rate,
            }),
            ..self
        }
    }
}

/// 税引前・税金・税引後の3行。税金が0のときは増減として見せない
pub fn tax_breakdown_cells(
    gross: ToneText,
    tax: ToneText,
    net: ToneText,
    [before, taxes, after]: [Option<Decimal>; 3],
) -> Vec<DetailCell> {
    vec![
        DetailCell::delta(labels::BEFORE_TAX, gross).with_yen(before),
        if tax.1 == SummaryTone::Neutral {
            DetailCell::plain(labels::TAX, tax.0)
        } else {
            DetailCell::delta(labels::TAX, tax)
        }
        .with_yen(taxes.map(|value| -value)),
        DetailCell::delta(labels::AFTER_TAX, net)
            .strong()
            .with_yen(after),
    ]
}

fn detail_sub(
    DetailSub {
        label,
        yen,
        amount,
        rate,
    }: DetailSub,
) -> impl IntoView {
    view! {
        <span class="detail-dialog-sub pnl-pair flex-wrap">
            <CopyAmount label yen kind=AmountKind::Delta text=amount.0 tone=amount.1 />
            {rate.map(|(text, tone)| view! {
                <Amount
                    kind=AmountKind::Delta
                    text=text
                    tone=tone
                    class="pnl-rate".to_string()
                />
            })}
        </span>
    }
}

fn detail_column(cells: Vec<DetailCell>) -> AnyView {
    view! {
        <dl class="detail-dialog-col">
            {cells
                .into_iter()
                .map(|cell| view! {
                    <div class="detail-dialog-row">
                        <dt class="detail-dialog-label">
                            {cell.prefix}{cell.label}
                            {cell.note.map(|note| view! {
                                <span class="ml-1 inline-block font-normal text-text-muted">{note}</span>
                            })}
                        </dt>
                        <dd class="detail-dialog-value">
                            <CopyAmount label=cell.label yen=cell.yen
                                kind=cell.kind
                                text=cell.value
                                tone=cell.tone
                                class=if cell.bold { "font-bold" } else { "" }.to_string()
                            />
                            {cell.sub.map(self::detail_sub)}
                        </dd>
                    </div>
                })
                .collect_view()}
        </dl>
    }
    .into_any()
}

#[component]
fn DetailCloseButton(on_close: impl Fn() + 'static) -> impl IntoView {
    view! {
        <Button
            variant=ButtonVariant::Secondary(ButtonSize::Md)
            class="detail-dialog-close-button".to_string()
            testid="detail-dialog-close"
            on_click=move |_| on_close()
        >
            {labels::DIALOG_CLOSE}
        </Button>
    }
}

#[component]
pub fn DetailListDialog(
    title: String,
    on_close: impl Fn() + Clone + Send + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <DialogShell title=title.clone() on_close=on_close.clone() testid="detail-list-dialog">
            <div class="detail-dialog-head">
                <h2 class="dialog-title">{title}</h2>
            </div>
            <div class="detail-dialog-body p-0">{children()}</div>
            <div class="detail-dialog-footer">
                <DetailCloseButton on_close />
            </div>
        </DialogShell>
    }
}

fn fill_breakdown(rows: Vec<Vec<DetailCell>>) -> impl IntoView {
    let headers = rows
        .first()?
        .iter()
        .map(|cell| view! { <th scope="col">{cell.label}</th> })
        .collect_view();
    Some(view! {
        <table class="receipt-fills">
            <caption>{labels::FILL_BREAKDOWN}</caption>
            <thead><tr>{headers}</tr></thead>
            <tbody>
                {rows.into_iter().map(|row| view! {
                    <tr>
                        {row.into_iter().map(|cell|view!{
                            <td>
                                <span aria-hidden="true">{cell.label}</span>
                                <CopyAmount label=cell.label yen=cell.yen kind=cell.kind text=cell.value tone=cell.tone />
                            </td>
                        }).collect_view()}
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    })
}

#[component]
pub fn DetailDialog(
    #[prop(into)] name: String,
    #[prop(into, optional)] code: String,
    #[prop(into, optional)] account: String,
    left: Vec<DetailCell>,
    right: Vec<DetailCell>,
    #[prop(optional)] stacked: bool,
    #[prop(optional)] fills: Vec<Vec<DetailCell>>,
    on_close: impl Fn() + Clone + Send + 'static,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into, optional)] product: String,
    #[prop(default = None)] fund_href: Option<String>,
) -> impl IntoView {
    view! {
        <DetailDialogShell name code product fund_href accounts=vec![account] on_close
            testid=testid.unwrap_or("detail-dialog")>
            <div class="detail-dialog-grid" class:detail-dialog-stacked=stacked>
                {detail_column(left)}
                {detail_column(right)}
            </div>
            {fill_breakdown(fills)}
        </DetailDialogShell>
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn DetailDialogShell(
    name: String,
    code: String,
    product: String,
    accounts: Vec<String>,
    #[prop(default = None)] fund_href: Option<String>,
    on_close: impl Fn() + Clone + Send + 'static,
    testid: &'static str,
    children: Children,
) -> impl IntoView {
    let footer_close = on_close.clone();
    let code_view = (!code.trim().is_empty()).then(|| code.clone());
    let normalized = shared::normalize::normalize_security_code(&code);
    let link_view = (product.trim() != labels::MUTUAL_FUND
        && crate::support::list_search::is_searchable_code(&normalized))
    .then_some(normalized);
    view! {
        <DialogShell title=name.clone() on_close testid>
            <div class="detail-dialog-head">
                <h2 class="dialog-title">
                    // 行全体が1つのボタンのため、銘柄名のコピーは行が開くこのダイアログの題名で行う
                    <CopyableInstrumentName
                        name
                        code
                        class="hit-area-44-y".to_string()
                    />
                </h2>
                <p class="detail-dialog-badges">
                    {code_view
                        .map(|code| {
                            view! { <span class="detail-dialog-code">{code}</span> }
                        })}
                    {accounts.into_iter()
                        .filter(|account| !account.trim().is_empty())
                        .map(|account| view! { <AccountBadge label=account /> })
                        .collect_view()}
                </p>
            </div>
            <div class="detail-dialog-body">
                {children()}
            </div>
            <div class="detail-dialog-footer">
                {fund_href.map(|href| view! {
                    <span class="lg:hidden">
                        <crate::ui::more_link::MoreLink href label=labels::ASSET_FUND_DETAIL_TITLE />
                    </span>
                })}
                {link_view
                    .map(|code| {
                        view! {
                            <SecurityCodeLink
                                value=code
                                variant=SecurityLinkVariant::Details
                            />
                        }
                    })}
                <DetailCloseButton on_close=footer_close />
            </div>
        </DialogShell>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str, tone: SummaryTone) -> ToneText {
        (value.to_string(), tone)
    }

    #[test]
    fn sub_tone_does_not_color_the_main_value() {
        let cell = DetailCell::plain(labels::MARKET_VALUE, "¥200,000".to_string())
            .strong()
            .with_sub(
                labels::VALUATION_PROFIT_LOSS,
                None,
                text("-¥50,000", SummaryTone::Loss),
                None,
            );
        assert!(cell.bold);
        assert_eq!(
            (cell.kind, cell.tone),
            (AmountKind::Plain, SummaryTone::Neutral)
        );
        assert_eq!(cell.sub.map(|sub| sub.amount.1), Some(SummaryTone::Loss));
    }

    #[test]
    fn tax_breakdown_shows_zero_tax_as_a_plain_amount() {
        let kinds = |tax| {
            tax_breakdown_cells(
                text("+¥500", SummaryTone::Gain),
                tax,
                text("+¥400", SummaryTone::Gain),
                [Some(Decimal::ZERO); 3],
            )
            .iter()
            .map(|cell| (cell.kind, cell.bold))
            .collect::<Vec<_>>()
        };
        let delta = (AmountKind::Delta, false);
        let net = (AmountKind::Delta, true);
        assert_eq!(kinds(text("-¥100", SummaryTone::Loss)), [delta, delta, net]);
        assert_eq!(
            kinds(text("¥0", SummaryTone::Neutral)),
            [delta, (AmountKind::Plain, false), net]
        );
    }
}
