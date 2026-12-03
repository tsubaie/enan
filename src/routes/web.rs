use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{home, locale};

pub fn routes(route: &mut Router) {
    route.get("/", home::show);
    route.put("/locale", locale::update);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
