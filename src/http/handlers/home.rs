use laravel::inertia::{self, Page, props};

#[laravel::auth::page(home)]
pub async fn show() -> Page {
    inertia::render("Home", props! { today => laravel::now().date().to_string() })
}
