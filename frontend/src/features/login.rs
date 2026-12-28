use crate::session;
use crate::ui::login_prompt::LoginPrompt;
use crate::ui::state::{Spinner, SpinnerSize};
use leptos::prelude::*;

#[component]
pub fn LoginPage() -> impl IntoView {
    let session = session::use_session();
    view! {
        <div class="login-page-screen">
            {move || {
                if !session.loaded.get() || session.user.get().is_some() {
                    view! { <Spinner size=SpinnerSize::Lg class="text-text-deep" /> }.into_any()
                } else {
                    view! { <LoginPrompt /> }.into_any()
                }
            }}
        </div>
    }
}
