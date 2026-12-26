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
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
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
    /// 数字の横に小さく出す補足(読み込み中など)
    #[prop(optional)]
    status: String,
    /// ラベルの横に小さく出す補足(基準日・更新待ちなど)。空なら出さない
    #[prop(optional, into)]
    label_note: String,
    #[prop(optional)] tone: SummaryTone,
    /// 項目ごとに付けたいクラス
    #[prop(optional, into)]
    extra_class: String,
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
        <div class=format!("summary-item {extra_class}") class:summary-wide=wide>
            <dt class="summary-label">
                <span class="summary-label-text">{label}</span>
                {(!label_note.is_empty())
                    .then(|| view! {
                        <span class="summary-label-note">{label_note.clone()}</span>
                    })}
            </dt>
            <dd class=format!("summary-value {size_class}")>
                <Amount text=value kind=kind tone=tone />
                {(!note.is_empty())
                    .then(|| view! {
                        <span class="summary-note">
                            <Amount
                                text=note.clone()
                                tone=note_tone
                                class=note_class.clone()
                            />
                        </span>
                    })}
                {(!status.is_empty())
                    .then(|| view! { <span class="summary-status">{status.clone()}</span> })}
            </dd>
        </div>
    }
}

/// PCの帯に残す従項目
#[derive(Clone, Debug, PartialEq)]
pub struct SummarySubItem {
    pub label: String,
    pub value: String,
    pub note: String,
    pub tone: SummaryTone,
    pub note_tone: SummaryTone,
    pub extra_class: String,
}

/// スマホの行に出す従項目
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryBreakdownEntry {
    pub label: String,
    pub value: String,
    pub tone: SummaryTone,
    pub rate: String,
    pub rate_tone: SummaryTone,
}

fn breakdown_item(entry: SummaryBreakdownEntry) -> impl IntoView {
    view! {
        <SummaryItem
            label=entry.label
            value=entry.value
            note=entry.rate
            note_tone=entry.rate_tone
            tone=entry.tone
        />
    }
}

#[component]
pub(crate) fn MobileSummaryDetails(items: Vec<SummaryBreakdownEntry>) -> impl IntoView {
    view! {
        <dl class="summary-band summary-band-rows lg:hidden">
            {items.into_iter().map(breakdown_item).collect_view()}
        </dl>
    }
}

/// 前日比・指標・取得総額の1行分
#[derive(Clone, Debug, PartialEq)]
pub struct MetricRow {
    pub label: String,
    pub value: String,
    pub tone: SummaryTone,
    pub pc_note: String,
    pub mobile_rate: String,
    pub rate_tone: SummaryTone,
}

/// 前日比の行と続く指標行を、PC/スマホ2表現に組み立てる
pub fn build_metric_rows(
    daily: MetricRow,
    tails: Vec<MetricRow>,
) -> (Vec<SummarySubItem>, Vec<SummaryBreakdownEntry>) {
    let mut rows = Vec::with_capacity(1 + tails.len());
    rows.push(daily);
    rows.extend(tails);
    let pc_items = rows
        .iter()
        .map(|row| SummarySubItem {
            label: row.label.clone(),
            value: row.value.clone(),
            note: row.pc_note.clone(),
            tone: row.tone,
            note_tone: row.rate_tone,
            extra_class: String::new(),
        })
        .collect();
    let breakdown = rows
        .into_iter()
        .map(|row| SummaryBreakdownEntry {
            label: row.label,
            value: row.value,
            tone: row.tone,
            rate: row.mobile_rate,
            rate_tone: row.rate_tone,
        })
        .collect();
    (pc_items, breakdown)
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
    children: Option<ChildrenFn>,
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
    /// PCの横並びに出す従項目(スマホでは breakdown を出す)
    #[prop(optional, into)]
    pc_items: Vec<SummarySubItem>,
    /// スマホの行に出す従項目
    #[prop(optional, into)]
    breakdown: Vec<SummaryBreakdownEntry>,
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
    let mut breakdown = breakdown;
    if mobile_empty {
        for item in &mut breakdown {
            item.value = labels::MISSING.to_string();
        }
    }
    let pending_note = date_note_text(&date_note);
    let label_note = primary_label_note(&primary_sub, &pending_note);
    view! {
        <div class="summary-band-grid" data-testid=testid_band>
            <div class="summary-band-pc max-lg:hidden">
                <dl class="summary-band-items" data-digits=max_digits.clamp(7, 12)>
                    {children.as_ref().map(|items| items())}
                    <SummaryItem
                        label=primary_label.clone()
                        value=primary_value.clone()
                        size=SummarySize::Primary
                        label_note=label_note.clone()
                        note=primary_note
                        note_tone=primary_note_tone
                        note_class="pnl-rate"
                        tone=primary_tone
                    />
                    {has_aux.then(|| view! {
                        <SummaryItem
                            label=aux.label.clone()
                            value=aux.value.clone()
                            note=aux.rate.clone()
                            note_tone=aux.rate_tone
                            note_class="pnl-rate"
                            tone=aux.tone
                        />
                    })}
                    {pc_items
                        .into_iter()
                        .map(|item| view! {
                            <SummaryItem
                                label=item.label
                                value=item.value
                                size=SummarySize::Secondary
                                note=item.note
                                note_tone=item.note_tone
                                tone=item.tone
                                extra_class=item.extra_class
                            />
                        })
                        .collect_view()}
                </dl>
            </div>
            <dl class="summary-band-rows lg:hidden" class:summary-period=has_period
                class:summary-long-amount=(max_digits >= 7)>
                {children.map(|items| items())}
                <SummaryItem
                    label=primary_label
                    value=if mobile_empty { labels::MISSING.to_string() } else { primary_value }
                    size=SummarySize::Primary
                    label_note=label_note
                    tone=primary_tone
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
                {breakdown.into_iter().map(breakdown_item).collect_view()}
            </dl>
        </div>
    }
}
