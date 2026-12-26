use crate::ui::amount::{Amount, AmountKind};
use crate::ui::labels;
use leptos::prelude::*;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

/// 集計帯の数字の大きさ。主は1つだけ、従はすべて同じ大きさにする
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SummarySize {
    /// 主
    Primary,
    /// 従
    #[default]
    Secondary,
}

/// 合計帯の金額の正負。円に丸めた表示値で決める。
/// 丸めると 0 になる小さな値は中立にし、3画面の帯で同じ決めを使う
pub fn band_tone(value: Decimal) -> SummaryTone {
    let rounded = value
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .normalize();
    SummaryTone::of_sign(rounded.cmp(&Decimal::ZERO))
}

/// 前日比の率。前日時点の評価額(当日評価額−前日比)を分母にする。
/// 分母が無い・0以下・欠測のときは None(「—」表示にするため空にしない)。
pub fn daily_rate(market: Option<Decimal>, daily: Option<Decimal>) -> Option<f64> {
    let daily = daily?;
    let previous = market? - daily;
    if previous <= Decimal::ZERO {
        return None;
    }
    daily
        .checked_div(previous)?
        .checked_mul(Decimal::ONE_HUNDRED)?
        .to_f64()
}

/// 集計帯の数字の色
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SummaryTone {
    /// 中立
    #[default]
    Neutral,
    /// プラス
    Gain,
    /// マイナス
    Loss,
}

impl SummaryTone {
    pub const fn of_sign(sign: Ordering) -> Self {
        match sign {
            Ordering::Less => Self::Loss,
            Ordering::Equal => Self::Neutral,
            Ordering::Greater => Self::Gain,
        }
    }

    /// 丸めずに 0 と比べる。NaN は色なし
    pub fn of_value(value: f64) -> Self {
        value.partial_cmp(&0.0).map_or(Self::Neutral, Self::of_sign)
    }
}

const fn tone_kind(tone: SummaryTone) -> AmountKind {
    match tone {
        SummaryTone::Gain | SummaryTone::Loss => AmountKind::Delta,
        SummaryTone::Neutral => AmountKind::Plain,
    }
}

pub(crate) fn amount_digits(values: impl IntoIterator<Item = Decimal>) -> usize {
    values
        .into_iter()
        .map(|value| value.abs())
        .max()
        .unwrap_or_default()
        .round()
        .to_string()
        .len()
}

/// 集計帯の1項目。ラベルと数字の組。
/// 全項目でラベルの上端と数字の基準線をそろえるために、帯の中で同じ作りを使う
#[component]
pub fn SummaryItem(
    #[prop(into)] label: String,
    #[prop(into)] value: String,
    #[prop(optional)] size: SummarySize,
    /// 数字の右に添える補足(率など)。値と同じ正負の色で出す
    #[prop(optional)]
    note: String,
    #[prop(optional)] note_tone: SummaryTone,
    /// 補足の幅を固定する追加クラス。評価損益の率には `pnl-rate` を付けて縦にそろえる
    #[prop(optional, into)]
    note_class: String,
    #[prop(optional)] note_visibility: NoteVisibility,
    #[prop(optional)] mobile_empty: bool,
    #[prop(optional)] desktop_only: bool,
    /// ラベルの横に小さく出す補足(基準日・更新待ちなど)。空なら出さない
    #[prop(optional, into)]
    label_note: String,
    #[prop(optional)] tone: SummaryTone,
) -> impl IntoView {
    let kind = tone_kind(tone);
    let wide = size == SummarySize::Primary
        || matches!(
            label.as_str(),
            labels::PURCHASE_AMOUNT
                | labels::RECEIVED_SALES
                | labels::SALE_VALUE
                | labels::MARKET_VALUE
                | labels::TOTAL_ACQUISITION
        );
    let size_class = match size {
        SummarySize::Primary => "summary-value-primary",
        SummarySize::Secondary => "summary-value-secondary",
    };
    view! {
        <div class="summary-item" class:summary-desktop=desktop_only class:summary-wide=wide>
            <dt class="summary-label">
                <span class="summary-label-text">{label}</span>
                {(!label_note.is_empty())
                    .then(|| view! {
                        <span class="summary-label-note">{label_note}</span>
                    })}
            </dt>
            <dd class=format!("summary-value {size_class}")>
                <Amount text=value kind=kind tone=tone class=if mobile_empty { "max-lg:hidden" } else { "" } />
                {mobile_empty.then(|| view! { <Amount text=labels::MISSING class="lg:hidden" /> })}
                {(!note.is_empty())
                    .then(|| view! {
                        <span class="summary-note"
                            class=("lg:hidden", note_visibility == NoteVisibility::Mobile)
                            class=("max-lg:hidden", note_visibility == NoteVisibility::Desktop)>
                            <Amount
                                text=note
                                tone=note_tone
                                class=note_class
                            />
                        </span>
                    })}
            </dd>
        </div>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteVisibility {
    #[default]
    Both,
    Desktop,
    Mobile,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetricRow {
    pub label: &'static str,
    pub value: String,
    pub tone: SummaryTone,
    pub note: String,
    pub note_tone: SummaryTone,
    pub note_visibility: NoteVisibility,
}

impl MetricRow {
    pub fn new(label: &'static str, value: String) -> Self {
        Self {
            label,
            value,
            ..Self::default()
        }
    }

    fn item(self, mobile_empty: bool, desktop_only: bool) -> impl IntoView {
        view! {
            <SummaryItem label=self.label value=self.value tone=self.tone
                note=self.note note_tone=self.note_tone note_visibility=self.note_visibility
                mobile_empty=mobile_empty desktop_only=desktop_only />
        }
    }
}

#[component]
pub(crate) fn MobileSummaryDetails(items: Vec<MetricRow>) -> impl IntoView {
    view! {
        <dl class="summary-band summary-band-rows lg:hidden">
            {items.into_iter().map(|row| row.item(false, false)).collect_view()}
        </dl>
    }
}

/// 補助1行(ホーム・資産管理の評価損益と率。取引明細はなし)。
/// 空のラベルは行なし扱いにする。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuxLine {
    pub label: String,
    pub value: String,
    pub rate: String,
    pub rate_tone: SummaryTone,
    pub tone: SummaryTone,
}

/// 主ラベルの横に小さく出す更新待ちの注記。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DateNote {
    pub show_pending: bool,
}

pub const fn aux_visible(aux: &AuxLine) -> bool {
    !aux.label.is_empty()
}

pub fn date_note_text(note: &DateNote) -> String {
    if note.show_pending {
        labels::PARTIAL_PENDING_UPDATE.to_string()
    } else {
        String::new()
    }
}

pub fn primary_label_note(primary_sub: &str, date_note: &str) -> String {
    if !primary_sub.is_empty() && !date_note.is_empty() {
        format!("{}{}{}", primary_sub, labels::TAG_SEPARATOR, date_note)
    } else if !primary_sub.is_empty() {
        primary_sub.to_string()
    } else {
        date_note.to_string()
    }
}

/// 集計帯の共通形。主役1つ・補助1行・従項目。
/// PCは縦線区切りの横並び、スマホはラベル左・数字右端の行を全項目常時表示する。
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn SummaryBand(
    /// 計算結果を主値として最後に置くときの内訳
    #[prop(optional)]
    children: Option<Children>,
    #[prop(into)] primary_label: String,
    #[prop(into)] primary_value: String,
    #[prop(optional)] primary_tone: SummaryTone,
    /// 主ラベルの下に小さく出す期間(取引明細の帯用。空なら出さない)
    #[prop(optional, into)]
    primary_sub: String,
    /// PCで主値の右に小さく出す補足(率など)。空なら出さない
    #[prop(optional, into)]
    primary_note: String,
    #[prop(optional)] primary_note_tone: SummaryTone,
    /// 補助1行(ホーム・資産管理の評価損益と率。取引明細は空のまま)
    #[prop(optional, into)]
    aux: AuxLine,
    #[prop(optional)] items: Vec<MetricRow>,
    /// スマホでは検索欄の下に移る保有情報
    #[prop(optional)]
    desktop_details: Vec<MetricRow>,
    /// 基準日と更新待ちの注記
    #[prop(optional, into)]
    date_note: DateNote,
    /// 選択や絞り込みを行う前の金額の最大桁数
    #[prop(optional)]
    max_digits: usize,
    #[prop(optional)] mobile_empty: bool,
    #[prop(optional)] testid_band: Option<&'static str>,
) -> impl IntoView {
    let has_aux = aux_visible(&aux);
    let has_period = !primary_sub.is_empty() || mobile_empty;
    let pending_note = date_note_text(&date_note);
    let label_note = primary_label_note(&primary_sub, &pending_note);
    view! {
        <div class="summary-band-grid" data-testid=testid_band>
            <dl class="summary-band-items summary-band-rows" class:summary-period=has_period
                class:summary-long-amount=(max_digits >= 7)
                style:--digits=max_digits.clamp(7, 12).to_string()>
                {children.map(|items| items())}
                <SummaryItem
                    label=primary_label
                    value=primary_value
                    size=SummarySize::Primary
                    label_note=label_note
                    note=primary_note
                    note_tone=primary_note_tone
                    note_visibility=NoteVisibility::Desktop
                    note_class="pnl-rate"
                    tone=primary_tone
                    mobile_empty=mobile_empty
                />
                {has_aux.then(|| view! {
                    <SummaryItem
                        label=aux.label
                        value=aux.value
                        note=aux.rate
                        note_tone=aux.rate_tone
                        note_class="pnl-rate"
                        tone=aux.tone
                    />
                })}
                {items.into_iter().map(|row| row.item(mobile_empty, false)).collect_view()}
                {desktop_details.into_iter().map(|row| row.item(false, true)).collect_view()}
            </dl>
        </div>
    }
}
