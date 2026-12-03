use laravel::inertia::{self, Page, props};

#[laravel::auth::page(home)]
pub async fn show() -> Page {
    inertia::render("Home", props! { now => laravel::now().timestamp().as_millisecond() })
}
