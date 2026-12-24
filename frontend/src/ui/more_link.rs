use leptos::prelude::*;

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos component props are owned by the view"
)]
pub fn MoreLink(
    #[prop(into)] href: String,
    #[prop(into)] label: String,
    #[prop(into, optional)] testid: String,
) -> impl IntoView {
    let testid = if testid.is_empty() {
        None
    } else {
        Some(testid)
    };
    view! {
        <a class="more-link" href=href data-testid=testid>
            {label}
            <span aria-hidden="true">" ›"</span>
        </a>
    }
}
