use crate::ui::amount::{Amount, AmountKind};
use crate::ui::badge::AccountBadge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogShell;
use crate::ui::labels;
use crate::ui::security_link::{CopyableInstrumentName, SecurityCodeLink, SecurityLinkVariant};
use crate::ui::summary::SummaryTone;
use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct DetailCell {
    pub label: &'static str,
    pub prefix: &'static str,
    pub note: Option<String>,
    pub value: String,
    pub tone: SummaryTone,
    pub bold: bool,
    pub kind: AmountKind,
    pub sub: Option<DetailSub>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetailSub {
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
            tone: SummaryTone::Neutral,
            bold: false,
            kind: AmountKind::Plain,
            sub: None,
        }
    }

    pub fn delta(label: &'static str, (value, tone): ToneText) -> Self {
        Self {
            tone,
            kind: AmountKind::Delta,
            ..Self::plain(label, value)
        }
    }

    pub fn strong(self) -> Self {
        Self { bold: true, ..self }
    }

    pub fn with_sub(self, amount: ToneText, rate: Option<ToneText>) -> Self {
        Self {
            sub: Some(DetailSub { amount, rate }),
            ..self
        }
    }
}

/// 税引前・税金・税引後の3行。税金が0のときは増減として見せない
pub fn tax_breakdown_cells(gross: ToneText, tax: ToneText, net: ToneText) -> Vec<DetailCell> {
    vec![
        DetailCell::delta(labels::BEFORE_TAX, gross),
        if tax.1 == SummaryTone::Neutral {
            DetailCell::plain(labels::TAX, tax.0)
        } else {
            DetailCell::delta(labels::TAX, tax)
        },
        DetailCell::delta(labels::AFTER_TAX, net).strong(),
    ]
}

fn detail_sub(DetailSub { amount, rate }: DetailSub) -> impl IntoView {
    view! {
        <span class="detail-dialog-sub pnl-pair flex-wrap">
            <Amount kind=AmountKind::Delta text=amount.0 tone=amount.1 />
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
                            <Amount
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
    #[prop(optional_no_strip)] subtitle: Option<&'static str>,
    title: String,
    on_close: impl Fn() + Clone + Send + 'static,
    children: Children,
) -> impl IntoView {
    view! {
        <DialogShell title=title.clone() on_close=on_close.clone() testid="detail-list-dialog">
            <div class="detail-dialog-head flex items-center justify-between">
                <h2 class="dialog-title">{title}</h2>
                {subtitle.map(|text| view! { <span class="text-label text-text-muted">{text}</span> })}
            </div>
            <div class="detail-dialog-body p-0">{children()}</div>
            <div class="detail-dialog-footer">
                <DetailCloseButton on_close />
            </div>
        </DialogShell>
    }
}

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn DetailDialog(
    #[prop(optional, into)] before_fields: ViewFnOnce,
    #[prop(into)] name: String,
    #[prop(into, optional)] code: String,
    #[prop(into, optional)] account: String,
    left: Vec<DetailCell>,
    right: Vec<DetailCell>,
    #[prop(optional)] stacked: bool,
    on_close: impl Fn() + Clone + Send + 'static,
    #[prop(optional)] testid: Option<&'static str>,
    #[prop(into, optional)] product: String,
) -> impl IntoView {
    let panel_testid = testid.unwrap_or("detail-dialog");
    let dialog_title = name.clone();
    let head_name = name.clone();
    let footer_close = on_close.clone();
    let code_text = code.clone();
    let code_for_copy = code.clone();
    let account_text = account.clone();
    let code_view = (!code_text.trim().is_empty()).then(|| code_text.clone());
    let account_view = (!account_text.trim().is_empty()).then_some(account_text.clone());
    let normalized = shared::normalize::normalize_security_code(&code);
    let link_view = (product.trim() != labels::MUTUAL_FUND
        && crate::support::list_search::is_searchable_code(&normalized))
    .then_some(normalized);
    view! {
        <DialogShell title=dialog_title on_close=on_close testid=panel_testid>
            <div class="detail-dialog-head">
                <h2 class="dialog-title">
                    // 行全体が1つのボタンのため、銘柄名のコピーは行が開くこのダイアログの題名で行う
                    <CopyableInstrumentName
                        name=head_name
                        code=code_for_copy
                        class="hit-area-44-y".to_string()
                    />
                </h2>
                <p class="detail-dialog-badges">
                    {code_view
                        .map(|code| {
                            view! { <span class="detail-dialog-code">{code}</span> }
                        })}
                    {account_view
                        .map(|account| {
                            view! { <AccountBadge label=account /> }
                        })}
                </p>
            </div>
            <div class="detail-dialog-body">
                {before_fields.run()}
                <div class="detail-dialog-grid" class:detail-dialog-stacked=stacked>
                    {detail_column(left)}
                    {detail_column(right)}
                </div>
            </div>
            <div class="detail-dialog-footer">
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
            .with_sub(text("-¥50,000", SummaryTone::Loss), None);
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
