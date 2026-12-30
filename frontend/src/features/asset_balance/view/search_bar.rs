use crate::features::asset_balance::AssetKind;
use crate::features::asset_balance::fund::AssetSearch;
use crate::features::asset_balance::portfolio::{SortOrder, SortTarget};
use crate::support::list_search::{self, SearchOption};
use crate::support::period::{self, Period};
use crate::ui::labels;
use crate::ui::more_link::MoreLink;
use crate::ui::period::{PeriodDraftContent, PeriodFilter, PeriodPopover};
use crate::ui::search_controls::{
    AddConditionButton, ConditionFields, ConditionValue, DialogMultiChoice, MultiChoicePanel,
    SearchClearButton, SearchCount, SearchTag, SearchTextInput,
};
use crate::ui::search_dialog::{
    SearchDialog, SearchDialogPeriod, SearchDialogSortSection, SortSelect,
};
use crate::ui::search_entry::{MobileSearchEntryShell, PcSearchEntry, SearchMetaRow};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConditionKind {
    Account,
    Course,
    Status,
}

impl ConditionKind {
    const EXTRAS: [Self; 2] = [Self::Course, Self::Status];

    const fn label(self) -> &'static str {
        match self {
            Self::Account => labels::ACCOUNT,
            Self::Course => labels::DISTRIBUTION_COURSE,
            Self::Status => labels::HOLDING_STATUS,
        }
    }

    const fn testid(self) -> &'static str {
        match self {
            Self::Account => "asset-condition-account",
            Self::Course => "asset-condition-course",
            Self::Status => "asset-condition-status",
        }
    }

    const fn dialog_testid(self) -> &'static str {
        match self {
            Self::Account => "asset-dialog-account",
            Self::Course => "asset-dialog-course",
            Self::Status => "asset-dialog-status",
        }
    }

    const fn selected(self, search: &AssetSearch) -> &Vec<String> {
        match self {
            Self::Account => &search.accounts,
            Self::Course => &search.courses,
            Self::Status => &search.statuses,
        }
    }

    const fn selected_mut(self, search: &mut AssetSearch) -> &mut Vec<String> {
        match self {
            Self::Account => &mut search.accounts,
            Self::Course => &mut search.courses,
            Self::Status => &mut search.statuses,
        }
    }
}

#[derive(Clone, Copy)]
struct Conditions {
    period: Option<PeriodFilter>,
    accounts: Memo<Vec<SearchOption>>,
    courses: Option<Memo<Vec<SearchOption>>>,
    statuses: Option<Memo<Vec<SearchOption>>>,
}

impl Conditions {
    fn extras(self) -> impl Iterator<Item = ConditionKind> {
        ConditionKind::EXTRAS
            .into_iter()
            .filter(move |kind| self.options(*kind).is_some())
    }

    const fn options(self, kind: ConditionKind) -> Option<Memo<Vec<SearchOption>>> {
        match kind {
            ConditionKind::Account => Some(self.accounts),
            ConditionKind::Course => self.courses,
            ConditionKind::Status => self.statuses,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ListSort<K: SortTarget> {
    pub kind: AssetKind,
    pub options: &'static [K],
    pub key: RwSignal<K>,
    pub order: RwSignal<SortOrder>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Popover {
    Period,
    Filter(ConditionKind),
}

/// 小窓の開閉状態と、閉じた後にフォーカスを戻すトリガーのボタン
#[derive(Clone, Copy)]
struct ConditionControls {
    open: RwSignal<Option<Popover>>,
    period_ref: NodeRef<leptos::html::Button>,
    account_ref: NodeRef<leptos::html::Button>,
    course_ref: NodeRef<leptos::html::Button>,
    status_ref: NodeRef<leptos::html::Button>,
}

impl ConditionControls {
    fn new() -> Self {
        Self {
            open: RwSignal::new(None),
            period_ref: NodeRef::new(),
            account_ref: NodeRef::new(),
            course_ref: NodeRef::new(),
            status_ref: NodeRef::new(),
        }
    }

    const fn trigger(&self, kind: ConditionKind) -> NodeRef<leptos::html::Button> {
        match kind {
            ConditionKind::Account => self.account_ref,
            ConditionKind::Course => self.course_ref,
            ConditionKind::Status => self.status_ref,
        }
    }

    fn toggle(&self, kind: Popover) {
        if self.open.get_untracked() == Some(kind) {
            self.open.set(None);
        } else {
            self.open.set(Some(kind));
        }
    }

    /// Esc・背景クリック・閉じるのどれで閉じても、トリガーのボタンへフォーカスを戻す
    fn finish(&self, kind: Popover) {
        self.open.set(None);
        let trigger = match kind {
            Popover::Period => self.period_ref,
            Popover::Filter(filter) => self.trigger(filter),
        };
        if let Some(button) = trigger.get() {
            let _ = button.focus();
        }
    }
}

fn toggle_filter(search: RwSignal<AssetSearch>, kind: ConditionKind, value: String) {
    search.update(|s| list_search::toggle_choice(kind.selected_mut(s), value));
}

/// 文字列の選択肢を表示名付きの検索選択肢に変える。口座・分配金コースで使う
fn search_options(options: Memo<Vec<String>>) -> Memo<Vec<SearchOption>> {
    Memo::new(move |_| {
        options
            .get()
            .into_iter()
            .map(|value| SearchOption {
                label: value.clone(),
                value,
            })
            .collect()
    })
}

#[component]
fn ConditionTags(search: RwSignal<AssetSearch>, period: Option<PeriodFilter>) -> impl IntoView {
    let tag = move |kind: ConditionKind| {
        let value =
            Memo::new(move |_| search.with(|s| kind.selected(s).join(labels::CONDITION_SEPARATOR)));
        view! {
            <SearchTag label=kind.label() value=value
                on_clear=move || search.update(|s| kind.selected_mut(s).clear()) />
        }
    };
    view! {
        <ConditionFields
            period=move || period.map(|filter| view! {
                <SearchTag label=labels::PERIOD
                    value=Memo::new(move |_| filter.applied.with(|query| period::date_tag_text(query)))
                    on_clear=move || search.update(|s| s.period = Period::default())
                />
            })
            account=move || tag(ConditionKind::Account)
            extra=move || ConditionKind::EXTRAS.map(tag)
        />
    }
}

/// PC とスマホの検索欄。資産管理と損益の各タブで使う
#[component]
pub(crate) fn AssetSearchControls<K: SortTarget>(
    #[prop(default = labels::ASSET_SEARCH_REGION)] search_label: &'static str,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    account_options: Memo<Vec<String>>,
    #[prop(optional)] period: Option<PeriodFilter>,
    #[prop(optional)] course_options: Option<Memo<Vec<String>>>,
    #[prop(optional)] status_options: Option<Memo<Vec<String>>>,
    sort: ListSort<K>,
    /// 条件の行に足す操作。渡すとスマホではページのリンクの代わりに出す
    #[prop(optional, into)]
    action: Option<ViewFn>,
) -> impl IntoView {
    let placeholder = labels::security_search_target(sort.kind == AssetKind::Fund);
    let conditions = Conditions {
        period,
        accounts: search_options(account_options),
        courses: course_options.map(search_options),
        statuses: status_options.map(search_options),
    };
    view! {
        <AssetSearchBar
            search_label
            placeholder
            search=search
            search_count=search_count
            conditions=conditions
            action=action.clone()
        />
        <AssetMobileSearchEntry
            search_label
            placeholder
            search=search
            search_count=search_count
            conditions=conditions
            sort=sort
            action=action
        />
    }
}

#[component]
fn AssetSearchBar(
    search_label: &'static str,
    placeholder: &'static str,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    conditions: Conditions,
    action: Option<ViewFn>,
) -> impl IntoView {
    let controls = ConditionControls::new();
    let has_anything = Signal::derive(move || search.with(|s| !s.is_empty()));
    let on_clear_all = move || search.update(|s| *s = AssetSearch::default());
    let input_value = move || search.with(|s| s.text.clone());
    let on_input = move |value: String| search.update(|s| s.text = value);

    let condition_button = move |kind: ConditionKind| {
        view! {
            <AddConditionButton
                label=kind.label()
                value=Memo::new(move |_| search.with(|s| {
                    let values = kind.selected(s).iter().map(String::as_str).collect::<Vec<_>>();
                    ConditionValue::choices(&values)
                }))
                expanded=move || controls.open.get() == Some(Popover::Filter(kind))
                node_ref=controls.trigger(kind)
                testid=kind.testid()
                on_click=move || controls.toggle(Popover::Filter(kind))
            />
        }
    };

    let show_composition = action.is_none();
    view! {
        <PcSearchEntry
            label=search_label
            loading=move || conditions.period.is_some_and(|p| p.show_spinner.get())
            input=move || view! {
                <SearchTextInput
                    placeholder
                    testid="asset-search-input-pc"
                    value=input_value
                    on_input=on_input
                />
            }
            count=move || view! {
                <SearchCount filtered=move || search_count.get().0 total=move || search_count.get().1 testid="asset-search-count" />
            }
            clear=move || view! {
                <SearchClearButton disabled=move || !has_anything.get() on_clear=on_clear_all testid="asset-search-clear" />
            }
            link=move || show_composition.then(|| self::composition_link("asset-composition-link-pc"))
        >
            <ConditionFields
                period=move || conditions.period.map(|filter| view! {
                    <AddConditionButton label=labels::PERIOD
                        value=Memo::new(move |_| filter.applied.with(|query| ConditionValue::period(query)))
                        expanded=move || controls.open.get() == Some(Popover::Period)
                        node_ref=controls.period_ref
                        on_click=move || controls.toggle(Popover::Period)
                    />
                })
                account=move || condition_button(ConditionKind::Account)
                extra=move || conditions.extras().map(condition_button).collect_view()
            />
            {action.map(|action| action.run())}
            {move || {
                controls.open.get().and_then(|popup| {
                    let close = move || controls.finish(popup);
                    match popup {
                        Popover::Period => conditions.period.map(|filter| view! {
                            <PeriodPopover
                                period=search.with_untracked(|s| s.period.clone())
                                years=filter.years
                                on_apply=move |period| search.update(|s| s.period = period)
                                on_close=close
                            />
                        }.into_any()),
                        Popover::Filter(kind) => conditions.options(kind).map(|options| view! {
                            <MultiChoicePanel
                                label=kind.label()
                                selected=Memo::new(move |_| search.with(|s| kind.selected(s).clone()))
                                on_toggle=move |value| toggle_filter(search, kind, value)
                                options=options
                                on_close=close
                            />
                        }.into_any()),
                    }
                })
            }}
        </PcSearchEntry>
    }
}

pub(crate) fn apply_asset_sheet_draft(search: RwSignal<AssetSearch>, draft: &AssetSearch) {
    search.set(draft.clone());
}

/// ダイアログのクリアは下書きの検索条件だけを消し、並べ替えは保つ
pub(crate) fn clear_asset_dialog_draft(draft: RwSignal<AssetSearch>) {
    draft.set(AssetSearch::default());
}

/// スマホの検索欄と並べ替えのダイアログ。PC の検索欄・条件の行は変えない
#[component]
fn AssetMobileSearchEntry<K: SortTarget>(
    search_label: &'static str,
    placeholder: &'static str,
    search: RwSignal<AssetSearch>,
    search_count: RwSignal<(usize, usize)>,
    conditions: Conditions,
    sort: ListSort<K>,
    action: Option<ViewFn>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <MobileSearchEntryShell
            entry_testid="asset-search-sheet-entry"
            search_label=search_label
            placeholder
            value=Signal::derive(move || search.with(|s| s.text.clone()))
            on_input=Callback::new(move |value| search.update(|s| s.text = value))
            search_input_testid="asset-search-input-inline"
            loading=move || conditions.period.is_some_and(|p| p.show_spinner.get())
            open=open
        >
            <ConditionTags search=search period=conditions.period />
            <SearchMetaRow clear=move || view! {
                <SearchClearButton
                    disabled=move || search.with(AssetSearch::is_empty)
                    on_clear=move || search.set(AssetSearch::default())
                />
            }>
                <SearchCount
                    filtered=move || search_count.get().0
                    total=move || search_count.get().1
                    testid="asset-search-count-mobile"
                />
                {action.map_or_else(
                    || self::composition_link("asset-composition-link").into_any(),
                    |action| action.run(),
                )}
            </SearchMetaRow>
        </MobileSearchEntryShell>
        {move || {
            open.get()
                .then(|| {
                    view! {
                        <AssetSearchDialog
                            search=search
                            open=open
                            conditions=conditions
                            sort=sort
                        />
                    }
                })
        }}
    }
}

pub(super) fn composition_link(testid: &'static str) -> impl IntoView {
    view! {
        <MoreLink
            href="/assetbalance/composition"
            label=labels::COMPOSITION_VIEW_LINK
            testid=testid
        />
    }
}

#[component]
fn AssetSearchDialog<K: SortTarget>(
    search: RwSignal<AssetSearch>,
    open: RwSignal<bool>,
    conditions: Conditions,
    sort: ListSort<K>,
) -> impl IntoView {
    let draft = RwSignal::new(search.get_untracked());
    let period = RwSignal::new(search.with_untracked(|s| s.period.clone()));
    let draft_sort = ListSort {
        key: RwSignal::new(sort.key.get_untracked()),
        order: RwSignal::new(sort.order.get_untracked()),
        ..sort
    };
    let do_search = move || {
        let mut next = draft.get_untracked();
        next.period = period.get_untracked();
        if let Some(filter) = conditions.period {
            next.period
                .normalize_for_apply(&filter.years.read_untracked());
        }
        apply_asset_sheet_draft(search, &next);
        sort.key.set(draft_sort.key.get_untracked());
        sort.order.set(draft_sort.order.get_untracked());
        open.set(false);
    };
    let field = move |kind: ConditionKind| {
        conditions.options(kind).map(|options| {
            view! {
                <DialogMultiChoice
                    label=kind.label()
                    testid=kind.dialog_testid()
                    selected=Memo::new(move |_| draft.with(|s| kind.selected(s).clone()))
                    options=options
                    on_toggle=move |value| toggle_filter(draft, kind, value)
                />
            }
        })
    };
    view! {
        <SearchDialog
            on_close=move || open.set(false)
            on_search=do_search
            on_clear=move || {clear_asset_dialog_draft(draft); period.set(Period::default());}
            clear_disabled=move || draft.with(|s| s.text.is_empty() && s.accounts.is_empty() && s.courses.is_empty() && s.statuses.is_empty()) && period.with(|p| p.date_all)
            testid="asset-search-sheet"
            period=move || conditions.period.map(|filter| view! {
                <SearchDialogPeriod>
                    <PeriodDraftContent draft=period years=filter.years has_years=|| true />
                </SearchDialogPeriod>
            })
            account=move || field(ConditionKind::Account)
            extra=move || ConditionKind::EXTRAS.map(field)
            sort=move || view! { <DialogSortSection sort=draft_sort period=period /> }
        />
    }
}

#[component]
fn DialogSortSection<K: SortTarget>(sort: ListSort<K>, period: RwSignal<Period>) -> impl IntoView {
    let target = SortSelect {
        testid: "asset-dialog-sort-target",
        value: Signal::derive(move || sort.key.get().value().to_string()),
        options: sort
            .options
            .iter()
            .map(|key| {
                (
                    key.value(),
                    Signal::derive(move || {
                        key.label_in(sort.kind, period.with(|p| !p.query.is_empty()))
                    }),
                )
            })
            .collect(),
        on_change: Callback::new(move |next: String| {
            if let Some(key) = sort.options.iter().find(|key| key.value() == next) {
                sort.key.set(*key);
                sort.order.set(key.initial_order());
            }
        }),
    };
    let order = SortSelect {
        testid: "asset-dialog-sort-order",
        value: Signal::derive(move || sort.order.get().value().to_string()),
        options: [SortOrder::Desc, SortOrder::Asc]
            .map(|order| {
                (
                    order.value(),
                    Signal::derive(move || order.label(sort.key.get())),
                )
            })
            .into(),
        on_change: Callback::new(move |next: String| {
            if let Some(order) = SortOrder::from_value(&next) {
                sort.order.set(order);
            }
        }),
    };
    view! { <SearchDialogSortSection target=target order=order /> }
}
