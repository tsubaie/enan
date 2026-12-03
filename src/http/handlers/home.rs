use laravel::inertia::{self, Page, props};

pub async fn show() -> Page {
    inertia::render("Home", props! { today => laravel::now().date().to_string() })
}
