use crate::session;
use crate::ui::login_prompt::{LoginLoading, LoginPageCenter, LoginPrompt};
use leptos::prelude::*;

#[component]
pub fn LoginPage() -> impl IntoView {
    let session = session::use_session();
    view! {
        <LoginPageCenter>
            {move || {
                if !session.loaded.get() || session.user.get().is_some() {
                    view! { <LoginLoading /> }.into_any()
                } else {
                    view! { <LoginPrompt /> }.into_any()
                }
            }}
        </LoginPageCenter>
    }
}
