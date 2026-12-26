mod api;
mod app;
mod csv_input;
mod features;
mod session;
mod settings;
mod support;
#[cfg(test)]
mod testing;
mod ui;
mod urls;

use app::App;

fn main() {
    console_error_panic_hook::set_once();
    if let Some(startup) = leptos::prelude::document().get_element_by_id("startup") {
        startup.remove();
    }
    leptos::mount::mount_to_body(|| leptos::prelude::view! { <App /> });
}
