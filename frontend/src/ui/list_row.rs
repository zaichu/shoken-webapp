use crate::ui::amount::{Amount, AmountKind};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::summary::{MetricRow, SummaryTone};
use crate::ui::total_row;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

pub(crate) fn use_media_query(query: &str) -> RwSignal<bool> {
    let Ok(Some(media)) = window().match_media(query) else {
        return RwSignal::new(crate::ui::dialog::is_pc_width());
    };
    let matches = RwSignal::new(media.matches());
    let callback = Closure::<dyn FnMut(_)>::new(move |event: web_sys::MediaQueryListEvent| {
        matches.set(event.matches());
    });
    media.set_onchange(Some(callback.as_ref().unchecked_ref()));
    let listener = send_wrapper::SendWrapper::new((media, callback));
    on_cleanup(move || listener.0.set_onchange(None));
    matches
}

pub(crate) fn use_table_layout() -> Memo<bool> {
    let media = self::use_media_query(&format!("print, {}", crate::ui::dialog::PC_WIDTH));
    let printing = self::use_printing();
    Memo::new(move |_| media.get() || printing.get())
}

// 印刷時はメディアクエリの通知より先に一覧が必要になる。
pub(crate) fn use_printing() -> RwSignal<bool> {
    let printing = RwSignal::new(false);
    let before = window_event_listener_untyped("beforeprint", move |_| printing.set(true));
    let after = window_event_listener_untyped("afterprint", move |_| printing.set(false));
    on_cleanup(move || {
        before.remove();
        after.remove();
    });
    printing
}

#[derive(Clone, Copy, Default)]
pub(crate) struct RowSelection {
    start: StoredValue<Option<(i32, i32)>>,
}

impl RowSelection {
    pub fn begin(self, event: &web_sys::MouseEvent) {
        self.start
            .set_value(Some((event.client_x(), event.client_y())));
    }

    pub fn selected_text(self, event: &web_sys::MouseEvent) -> bool {
        let Some(start) = self.start.write_value().take() else {
            return false;
        };
        if start == (event.client_x(), event.client_y()) {
            return false;
        }
        let Some(selection) = web_sys::window()
            .and_then(|window| window.get_selection().ok().flatten())
            .filter(|selection| !selection.is_collapsed())
        else {
            return false;
        };
        event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest("tr").ok().flatten())
            .is_some_and(|row| row.contains(selection.anchor_node().as_ref()))
    }
}

fn row_body(
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    secondary: Option<impl IntoView + 'static>,
) -> impl IntoView {
    view! {
        <div class="list-row">
            <div class="list-row-main">
                <span class="list-row-name">{name}</span>
                <span class="list-row-primary">{primary}</span>
            </div>
            <div class="list-row-sub">
                <span class="list-row-meta">{meta}</span>
                {secondary
                    .map(|secondary| {
                        view! { <span class="list-row-secondary">{secondary}</span> }
                    })}
            </div>
        </div>
    }
}

/// 銘柄の行の見出し。PC の表の列と同じく、コード・銘柄名の順に並べる
pub fn security_name(code: Option<String>, name: String) -> impl IntoView {
    view! {
        {code.filter(|code| !code.trim().is_empty()).map(|code| view! { <span class="list-row-code">{code}</span> })}
        {name}
    }
}

#[component]
pub fn ListRow(
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    secondary: impl IntoView + 'static,
) -> impl IntoView {
    row_body(name, primary, meta, Some(secondary))
}

#[component]
pub fn ListRowButton(
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    secondary: impl IntoView + 'static,
    #[prop(optional)] testid: Option<&'static str>,
    on_click: impl Fn(leptos::ev::MouseEvent) + 'static,
) -> impl IntoView {
    view! {
        <Button
            variant=ButtonVariant::RowButton
            testid=testid.unwrap_or("list-row-button")
            aria_haspopup="dialog"
            on_click=on_click
        >
            {row_body(name, primary, meta, Some(secondary))}
        </Button>
    }
}

/// 押すと詳細が開き、見出しの下にラベル付きの金額を並べる行
#[component]
pub fn ListRowButtonWithItems(
    name: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    items: Vec<MetricRow>,
    on_click: impl Fn(leptos::ev::MouseEvent) + 'static,
) -> impl IntoView {
    let body = view! {
        <div>
            <div class="list-row-heading">
                <span class="list-row-name">{name}</span>
                <span class="list-row-meta">{meta}</span>
            </div>
            {total_row::metric_list("list-row-items", items)}
        </div>
    };
    view! {
        <Button
            variant=ButtonVariant::RowButton
            testid="list-row-button"
            aria_haspopup="dialog"
            on_click=on_click
        >
            {body}
        </Button>
    }
}

#[component]
pub fn ListRowButtonWithDate(
    date: String,
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    testid: &'static str,
    on_click: impl Fn(leptos::ev::MouseEvent) + 'static,
) -> impl IntoView {
    view! {
        <Button variant=ButtonVariant::RowButton testid=testid aria_haspopup="dialog" on_click=on_click>
            <span class="list-row-main">
                <span class="flex min-w-0 flex-1 items-baseline">
                    <span class="list-row-meta">{date}</span>
                    <span class="list-row-name">{name}</span>
                </span>
                <span class="list-row-primary">{primary}</span>
            </span>
        </Button>
    }
}

#[component]
pub fn ListRowButtonWithoutSecondary(
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    #[prop(optional)] testid: Option<&'static str>,
    on_click: impl Fn(leptos::ev::MouseEvent) + 'static,
) -> impl IntoView {
    view! {
        <Button
            variant=ButtonVariant::RowButton
            testid=testid.unwrap_or("list-row-button")
            aria_haspopup="dialog"
            on_click=on_click
        >
            {row_body(name, primary, meta, None::<()>)}
        </Button>
    }
}

#[component]
pub fn ListRowLink(
    href: String,
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    secondary: impl IntoView + 'static,
) -> impl IntoView {
    let body = view! {
        <div class="list-row-main items-start">
            <div class="list-row flex-1">
                <span class="list-row-name">{name}</span>
                <span class="list-row-meta text-label">{meta}</span>
            </div>
            <div class="list-row list-row-values">
                <span class="list-row-primary">{primary}</span>
                <span class="list-row-secondary text-label">{secondary}</span>
            </div>
        </div>
    };
    view! {
        <a class="list-row-action" href=href>
            {body}
        </a>
    }
}

#[component]
pub fn ListRowStatic(
    name: impl IntoView + 'static,
    primary: impl IntoView + 'static,
    meta: impl IntoView + 'static,
    secondary: impl IntoView + 'static,
) -> impl IntoView {
    view! {
        <div class="list-row-action-static">
            {row_body(name, primary, meta, Some(secondary))}
        </div>
    }
}

/// 月見出しの右に出す小計。ラベルと金額を分け、金額は `Amount` の種別で
/// 正負の色を付ける(受取額・損益は Delta、その他は Plain)。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupSummary {
    pub label: String,
    pub value: String,
    pub kind: AmountKind,
    pub tone: SummaryTone,
}

#[component]
pub fn ListGroupHeader(label: String, summary: Option<GroupSummary>) -> impl IntoView {
    view! {
        <div class="list-group-header">
            <span class="list-group-title">{label}</span>
            {summary.map(|item| view! {
                <span class="list-group-summary">
                    <span>{item.label}</span>
                    {" "}
                    <Amount
                        kind=item.kind
                        text=item.value
                        tone=item.tone
                    />
                </span>
            })}
        </div>
    }
}
