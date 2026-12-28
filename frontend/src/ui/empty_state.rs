use crate::ui::button::{ButtonSize, ButtonVariant, LinkButton};
use crate::ui::labels;
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyStateIcon {
    Search,
    Warning,
}

impl EmptyStateIcon {
    const fn path(self) -> &'static str {
        match self {
            Self::Warning => {
                "M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"
            }
            Self::Search => "M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z",
        }
    }
}

#[component]
pub fn CsvEmptyState(
    title: &'static str,
    #[prop(optional)] description: Option<&'static str>,
) -> impl IntoView {
    view! {
        <EmptyState title=title description=description>
            <LinkButton variant=ButtonVariant::Primary(ButtonSize::Md) href="/csv">
                {labels::CSV_IMPORT}
            </LinkButton>
        </EmptyState>
    }
}

#[component]
pub fn EmptyState(
    #[prop(into)] title: String,
    #[prop(optional_no_strip)] description: Option<&'static str>,
    #[prop(optional)] icon: Option<EmptyStateIcon>,
    #[prop(optional)] framed: bool,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="empty-state" class:empty-state-framed=framed data-testid="empty-state">
            <div class="flex min-w-0 items-start gap-2">
                {icon.map(|icon| {
                    view! {
                        <span class="mt-0.5 shrink-0 text-text-faint" aria-hidden="true">
                            <svg
                                class="h-5 w-5"
                                fill="none"
                                viewBox="0 0 24 24"
                                stroke="currentColor"
                                aria-hidden="true"
                            >
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="1.5"
                                    d=icon.path()
                                />
                            </svg>
                        </span>
                    }
                })}
                <div class="min-w-0 flex-1">
                    <h3 class="text-body font-bold text-text-deep">{title}</h3>
                    {description.map(|description| {
                        view! {
                            <p class="mt-0.5 text-cell font-normal text-text-muted">{description}</p>
                        }
                    })}
                </div>
            </div>
            {children.map(|children| children())}
        </div>
    }
}
