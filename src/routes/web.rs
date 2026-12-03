use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{code_logins, home, locale, login_codes, sessions, tasks};

pub fn routes(route: &mut Router) {
    route.put("/locale", locale::update);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route
            .post("/login", sessions::store)
            .middleware(Throttle::per_minute(10).bucket("login"));
        route.get("/login/code", login_codes::create);
        route
            .post("/login/code", login_codes::store)
            .middleware(Throttle::per_minute(10).bucket("login-code"));
        route
            .post("/login/code/sign-in", code_logins::store)
            .middleware(Throttle::per_minute(10).bucket("code-login"));
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", home::show);
        route.get("/tasks", tasks::index);
        route.post("/tasks", tasks::store);
        route.delete("/logout", sessions::destroy);
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
