use crate::ui::amount::{Amount, AmountKind};
use crate::ui::format;
use crate::ui::labels;
use leptos::prelude::*;
use rust_decimal::{Decimal, RoundingStrategy};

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
pub fn band_signs(value: Decimal) -> (bool, bool) {
    let rounded = value
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .normalize();
    (rounded < Decimal::ZERO, rounded > Decimal::ZERO)
}

/// 合計帯の金額の正負(f64 用)。表示は円に丸めるので丸めた表示値で決め、
/// 欠測・非数値は中立にする。Decimal に載らない値は書式と同じ丸めで決める
pub fn band_valuation_signs(amount: Option<f64>) -> (bool, bool) {
    let Some(value) = amount else {
        return (false, false);
    };
    if let Some(decimal) = format::f64_to_decimal(value) {
        return band_signs(decimal);
    }
    if value.is_nan() {
        (false, false)
    } else {
        let rounded = format::intl_fixed(value, 0);
        (rounded < 0.0, rounded > 0.0)
    }
}

/// 前日比の率。前日時点の評価額(当日評価額−前日比)を分母にする。
/// 分母が無い・0以下・欠測のときは None(「—」表示にするため空にしない)。
pub fn daily_rate(market: Option<f64>, daily: Option<f64>) -> Option<f64> {
    match (market, daily) {
        (Some(market), Some(daily)) if market - daily > 0.0 => {
            Some(daily / (market - daily) * 100.0)
        }
        _ => None,
    }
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

const fn tone_amount(tone: SummaryTone) -> (AmountKind, bool, bool) {
    match tone {
        SummaryTone::Gain => (AmountKind::Delta, false, true),
        SummaryTone::Loss => (AmountKind::Delta, true, false),
        SummaryTone::Neutral => (AmountKind::Plain, false, false),
    }
}

const fn tone_of(negative: bool, positive: bool) -> SummaryTone {
    if negative {
        SummaryTone::Loss
    } else if positive {
        SummaryTone::Gain
    } else {
        SummaryTone::Neutral
    }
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
    #[prop(optional)] note_negative: bool,
    #[prop(optional)] note_positive: bool,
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
    let (kind, negative, positive) = tone_amount(tone);
    let size_class = match size {
        SummarySize::Primary => "summary-value-primary",
        SummarySize::Secondary => "summary-value-secondary",
    };
    view! {
        <div class=format!("summary-item {extra_class}")>
            <dt class="summary-label">
                <span class="summary-label-text">{label}</span>
                {(!label_note.is_empty())
                    .then(|| view! {
                        <span class="summary-label-note">{label_note.clone()}</span>
                    })}
            </dt>
            <dd class=format!("summary-value {size_class}")>
                <Amount text=value kind=kind negative=negative positive=positive />
                {(!note.is_empty())
                    .then(|| view! {
                        <span class="summary-note">
                            <Amount
                                text=note.clone()
                                negative=note_negative
                                positive=note_positive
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
    pub note_negative: bool,
    pub note_positive: bool,
    pub extra_class: String,
}

/// スマホの行に出す従項目
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryBreakdownEntry {
    pub label: String,
    pub value: String,
    pub negative: bool,
    pub positive: bool,
    pub rate: String,
    pub rate_negative: bool,
    pub rate_positive: bool,
}

/// 前日比・指標・取得総額の1行分
#[derive(Clone, Debug, PartialEq)]
pub struct MetricRow {
    pub label: String,
    pub value: String,
    pub negative: bool,
    pub positive: bool,
    pub pc_note: String,
    pub mobile_rate: String,
    pub rate_negative: bool,
    pub rate_positive: bool,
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
            tone: tone_of(row.negative, row.positive),
            note_negative: row.rate_negative,
            note_positive: row.rate_positive,
            extra_class: String::new(),
        })
        .collect();
    let breakdown = rows
        .into_iter()
        .map(|row| SummaryBreakdownEntry {
            label: row.label,
            value: row.value,
            negative: row.negative,
            positive: row.positive,
            rate: row.mobile_rate,
            rate_negative: row.rate_negative,
            rate_positive: row.rate_positive,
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
    pub rate_negative: bool,
    pub rate_positive: bool,
    pub negative: bool,
    pub positive: bool,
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
    #[prop(into)] primary_label: String,
    #[prop(into)] primary_value: String,
    #[prop(optional)] primary_negative: bool,
    #[prop(optional)] primary_positive: bool,
    /// 主ラベルの下に小さく出す期間(取引明細の帯用。空なら出さない)
    #[prop(optional, into)]
    primary_sub: String,
    /// 主値の右に小さく出す補足(率など)。空なら出さない
    #[prop(optional, into)]
    primary_note: String,
    #[prop(optional)] primary_note_negative: bool,
    #[prop(optional)] primary_note_positive: bool,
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
    #[prop(optional)] testid_band: Option<&'static str>,
) -> impl IntoView {
    let has_aux = aux_visible(&aux);
    let pending_note = date_note_text(&date_note);
    let label_note = primary_label_note(&primary_sub, &pending_note);
    let primary_tone = tone_of(primary_negative, primary_positive);
    let aux_tone = tone_of(aux.negative, aux.positive);
    view! {
        <div class="summary-band-grid" data-testid=testid_band>
            <div class="summary-band-pc max-lg:hidden">
                <dl class="summary-band-items">
                    <SummaryItem
                        label=primary_label.clone()
                        value=primary_value.clone()
                        size=SummarySize::Primary
                        label_note=label_note.clone()
                        note=primary_note.clone()
                        note_negative=primary_note_negative
                        note_positive=primary_note_positive
                        note_class="pnl-rate"
                        tone=primary_tone
                    />
                    {has_aux.then(|| view! {
                        <SummaryItem
                            label=aux.label.clone()
                            value=aux.value.clone()
                            note=aux.rate.clone()
                            note_negative=aux.rate_negative
                            note_positive=aux.rate_positive
                            note_class="pnl-rate"
                            tone=aux_tone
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
                                note_negative=item.note_negative
                                note_positive=item.note_positive
                                tone=item.tone
                                extra_class=item.extra_class
                            />
                        })
                        .collect_view()}
                </dl>
            </div>
            <dl class="summary-band-rows lg:hidden">
                <SummaryItem
                    label=primary_label
                    value=primary_value
                    size=SummarySize::Primary
                    label_note=label_note
                    note=primary_note
                    note_negative=primary_note_negative
                    note_positive=primary_note_positive
                    note_class="pnl-rate"
                    tone=primary_tone
                />
                {has_aux.then(|| view! {
                    <SummaryItem
                        label=aux.label
                        value=aux.value
                        note=aux.rate
                        note_negative=aux.rate_negative
                        note_positive=aux.rate_positive
                        note_class="pnl-rate"
                        tone=aux_tone
                    />
                })}
                {breakdown
                    .into_iter()
                    .map(|entry| view! {
                        <SummaryItem
                            label=entry.label
                            value=entry.value
                            size=SummarySize::Secondary
                            note=entry.rate
                            note_negative=entry.rate_negative
                            note_positive=entry.rate_positive
                            tone=tone_of(entry.negative, entry.positive)
                        />
                    })
                    .collect_view()}
            </dl>
        </div>
    }
}
