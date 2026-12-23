use crate::settings::{self, Theme};
use crate::ui::labels;
use crate::ui::login_prompt::GoogleLoginButton;
use leptos::prelude::*;

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "splitting the function is handled separately"
)]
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
        <header class="intro-hero">
            <div class="intro-container intro-hero-content">
                <a class="intro-brand" href="/" aria-label=labels::page_frame_top_label()>
                    <svg class="intro-brand-mark" viewBox="0 0 28 27" fill="none" aria-hidden="true">
                        <rect width="28" height="27" rx="6" fill="var(--color-white)"/>
                        <rect x="6" y="16" width="4" height="5" rx="1" fill="var(--color-brand)"/>
                        <rect x="12" y="11" width="4" height="10" rx="1" fill="var(--color-brand)"/>
                        <rect x="18" y="6" width="4" height="15" rx="1" fill="var(--color-chart-1)"/>
                    </svg>
                    <span>{labels::APP_NAME}</span>
                </a>
                <div class="intro-hero-layout">
                    <div class="intro-hero-copy">
                        <h1>{labels::INTRO_HERO_TITLE}</h1>
                        <p>{labels::INTRO_HERO_DESCRIPTION}</p>
                        <GoogleLoginButton />
                    </div>
                    <picture class="intro-hero-visual">
                        <source
                            media=dark_mobile_media
                            srcset="/images/login/home-mobile-dark.png"
                            width="390"
                            height="512"
                        />
                        <source
                            media=dark_media
                            srcset="/images/login/home-desktop-dark.png"
                            width="1280"
                            height="585"
                        />
                        <source
                            media="(max-width: 760px)"
                            srcset="/images/login/home-mobile.png"
                            width="390"
                            height="512"
                        />
                        <img
                            src="/images/login/home-desktop.png"
                            width="1280"
                            height="585"
                            alt=labels::INTRO_HERO_IMAGE_ALT
                            fetchpriority="high"
                        />
                    </picture>
                </div>
            </div>
        </header>
        <div class="intro-container intro-features">
            <section class="intro-feature">
                <div class="intro-feature-copy">
                    <h2>{labels::INTRO_HOLDINGS_TITLE}</h2>
                    <p>{labels::INTRO_HOLDINGS_DESCRIPTION}</p>
                </div>
                <figure class="intro-feature-visual">
                    <picture class="contents">
                        <source media=dark_media srcset="/images/login/holdings-dark.png" />
                        <img
                            src="/images/login/holdings.png"
                            width="390"
                            height="270"
                            alt=labels::INTRO_HOLDINGS_IMAGE_ALT
                            loading="lazy"
                        />
                    </picture>
                </figure>
            </section>
            <section class="intro-feature">
                <div class="intro-feature-copy">
                    <h2>{labels::INTRO_TRANSACTIONS_TITLE}</h2>
                    <p>{labels::INTRO_TRANSACTIONS_DESCRIPTION}</p>
                </div>
                <figure class="intro-feature-visual">
                    <picture class="contents">
                        <source media=dark_media srcset="/images/login/transactions-dark.png" />
                        <img
                            src="/images/login/transactions.png"
                            width="390"
                            height="254"
                            alt=labels::INTRO_TRANSACTIONS_IMAGE_ALT
                            loading="lazy"
                        />
                    </picture>
                </figure>
            </section>
            <section class="intro-feature">
                <div class="intro-feature-copy">
                    <h2>{labels::INTRO_DIVIDENDS_TITLE}</h2>
                    <p>{labels::INTRO_DIVIDENDS_DESCRIPTION}</p>
                </div>
                <figure class="intro-feature-visual">
                    <picture>
                        <source
                            media=dark_mobile_media
                            srcset="/images/login/dividends-mobile-dark.png"
                            width="366"
                            height="464"
                        />
                        <source
                            media=dark_media
                            srcset="/images/login/dividends-desktop-dark.png"
                            width="796"
                            height="451"
                        />
                        <source
                            media="(max-width: 760px)"
                            srcset="/images/login/dividends-mobile.png"
                            width="366"
                            height="464"
                        />
                        <img
                            src="/images/login/dividends-desktop.png"
                            width="796"
                            height="451"
                            alt=labels::INTRO_DIVIDENDS_IMAGE_ALT
                            loading="lazy"
                        />
                    </picture>
                </figure>
            </section>
        </div>
        <footer class="intro-bottom-cta">
            <div class="intro-container intro-bottom-cta-content">
                <strong>{labels::APP_NAME}</strong>
                <GoogleLoginButton />
            </div>
        </footer>
        </div>
    }
}
