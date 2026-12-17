use crate::session;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::card::{Card, CardVariant};
use crate::ui::labels;
use crate::ui::state::{Spinner, SpinnerSize};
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
pub fn LoginPageCenter(children: Children) -> impl IntoView {
    const DESKTOP_LINE: &str = "M-40 650 C120 642 198 596 318 612 S490 566 590 576 S762 520 866 526 S1038 426 1142 442 S1305 322 1480 292";
    const MOBILE_LINE: &str = "M-40 590 C120 582 205 560 318 566 S470 548 600 548 S790 532 920 532 S1090 510 1210 506 S1370 494 1480 490";
    let desktop_area = format!("{DESKTOP_LINE} V940 H-40 Z");
    let mobile_area = format!("{MOBILE_LINE} V940 H-40 Z");
    view! {
        <div class="login-page-screen">
            <svg class="login-chart" viewBox="0 0 1440 900" preserveAspectRatio="none" aria-hidden="true">
                <defs>
                    <linearGradient id="login-chart-fill" x1="0" x2="0" y1="0" y2="1">
                        <stop offset="0" stop-color="var(--color-chart-1)" stop-opacity="0.11"/>
                        <stop offset="1" stop-color="var(--color-chart-1)" stop-opacity="0.015"/>
                    </linearGradient>
                </defs>
                <path class="login-chart-desktop" d=desktop_area fill="url(#login-chart-fill)"/>
                <path class="login-chart-mobile" d=mobile_area fill="url(#login-chart-fill)"/>
            </svg>
            {children()}
            <svg class="login-chart login-chart-outline" viewBox="0 0 1440 900" preserveAspectRatio="none" aria-hidden="true">
                <path class="login-chart-desktop login-chart-line" d=DESKTOP_LINE/>
                <path class="login-chart-mobile login-chart-line" d=MOBILE_LINE/>
            </svg>
        </div>
    }
}

#[component]
pub fn LoginLoading() -> impl IntoView {
    view! {
        <div class="login-loading">
            <Spinner size=SpinnerSize::Lg class="text-text-deep" />
        </div>
    }
}

#[component]
pub fn GoogleLoginButton() -> impl IntoView {
    let session = session::use_session();
    view! {
        <Button
            variant=ButtonVariant::GoogleLogin
            on_click=move |_| session.login()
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
fn BrandMark() -> impl IntoView {
    view! {
        <svg class="login-brand-mark" viewBox="0 0 48 48" fill="none" aria-hidden="true">
            <rect width="48" height="48" rx="12" fill="var(--color-page)"/>
            <rect x="12" y="29" width="6" height="10" rx="1.5" fill="var(--color-design-header-logo-mark)"/>
            <rect x="21" y="21" width="6" height="18" rx="1.5" fill="var(--color-design-header-logo-mark)"/>
            <rect x="30" y="12" width="6" height="27" rx="1.5" fill="var(--color-design-header-logo-mark)"/>
        </svg>
    }
}
