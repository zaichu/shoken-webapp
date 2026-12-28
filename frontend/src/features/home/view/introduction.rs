use crate::settings::{self, Theme};
use crate::ui::labels;
use crate::ui::login_prompt::{BrandMark, GoogleLoginButton};
use leptos::prelude::*;

#[component]
pub(super) fn HomeIntroduction() -> impl IntoView {
    let theme = settings::use_settings().theme;
    let dark_media = move || match theme.get() {
        Theme::System => "(prefers-color-scheme: dark)",
        Theme::Dark => "all",
        Theme::Light => "not all",
    };
    let dark_mobile_media = move || match theme.get() {
        Theme::System => "(prefers-color-scheme: dark) and (max-width: 760px)",
        Theme::Dark => "(max-width: 760px)",
        Theme::Light => "not all",
    };

    view! {
        <div class="home-introduction">
            <a class="intro-brand" href="/" aria-label=labels::page_frame_top_label()>
                <BrandMark />
                <span>{labels::APP_NAME}</span>
            </a>
            <div class="intro-hero-copy">
                <h1>
                    <span>{labels::INTRO_HERO_TITLE}</span><wbr/><span>{labels::INTRO_HERO_END}</span>
                </h1>
                <p>{labels::INTRO_HERO_DESCRIPTION}</p>
                <GoogleLoginButton />
            </div>
            <picture class="intro-hero-visual">
                <source media=dark_mobile_media srcset="/images/login/home-mobile-dark.webp" />
                <source media=dark_media srcset="/images/login/home-desktop-dark.webp" />
                <source media="(max-width: 760px)" srcset="/images/login/home-mobile.webp" />
                <img
                    src="/images/login/home-desktop.webp"
                    width="2560"
                    height="1592"
                    alt=labels::INTRO_HERO_IMAGE_ALT
                    fetchpriority="high"
                />
            </picture>
        </div>
    }
}
