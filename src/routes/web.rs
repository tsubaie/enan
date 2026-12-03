use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{code_logins, login_codes, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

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
