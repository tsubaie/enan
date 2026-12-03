use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{code_logins, home, locale, login_codes};

pub fn routes(route: &mut Router) {
    route.get("/", home::show);
    route.put("/locale", locale::update);

    route
        .post("/login/code", login_codes::store)
        .middleware(Throttle::per_minute(10).bucket("login-code"));
    route
        .post("/login/code/sign-in", code_logins::store)
        .middleware(Throttle::per_minute(10).bucket("code-login"));

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
