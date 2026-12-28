use crate::session;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::card::{Card, CardVariant};
use crate::ui::labels;
use leptos::prelude::*;

#[component]
pub fn LoginPrompt() -> impl IntoView {
    view! {
        <section class="login-card-shell" aria-label=labels::LOGIN_PROMPT_LABEL>
            <Card variant=CardVariant::Login testid="login-prompt">
                <h1 class="login-brand">
                    <BrandMark />
                    <span>{labels::APP_NAME}</span>
                </h1>
                <GoogleLoginButton />
            </Card>
        </section>
    }
}

#[component]
pub fn GoogleLoginButton() -> impl IntoView {
    view! {
        <Button
            variant=ButtonVariant::GoogleLogin
            on_click=move |_| session::SessionStore::login()
        >
            <img
                class="google-login-logo"
                src="/images/login/google-g.png"
                width="200"
                height="204"
                alt=""
                aria-hidden="true"
            />
            {labels::GOOGLE_LOGIN}
        </Button>
    }
}

#[component]
pub fn BrandMark() -> impl IntoView {
    view! {
        <svg class="login-brand-mark" viewBox="0 0 28 27" fill="currentColor" aria-hidden="true">
            <rect x="6" y="16" width="4" height="5" rx="1"/>
            <rect x="12" y="11" width="4" height="10" rx="1"/>
            <rect x="18" y="6" width="4" height="15" rx="1"/>
        </svg>
    }
}
