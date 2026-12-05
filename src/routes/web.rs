use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    code_logins, comment_likes, comment_pins, comments, home, locale, login_codes, people, person_deletions,
    person_restorations, sessions, task_completions, task_deletions, task_groups, task_promotions, task_reopenings,
    task_restorations, task_subtask_orders, tasks,
};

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
        route.patch("/tasks/{task}", tasks::update);
        route.delete("/tasks/{task}", tasks::destroy);
        route.post("/tasks/{task}/restoration", task_restorations::store);
        route.post("/tasks/{task}/completion", task_completions::store);
        route.delete("/tasks/{task}/completion", task_completions::destroy);
        route.post("/tasks/{task}/reopening", task_reopenings::store);
        route.post("/tasks/{task}/promotion", task_promotions::store);
        route.put("/tasks/{task}/subtask-order", task_subtask_orders::update);
        route.post("/tasks/groups", task_groups::store);
        route.post("/tasks/deletions", task_deletions::store);
        route.delete("/tasks/deletions/{op}", task_deletions::destroy);
        route.get("/people", people::index);
        route.post("/people", people::store);
        route.post("/people/deletions", person_deletions::store);
        route.delete("/people/deletions/{op}", person_deletions::destroy);
        route.patch("/people/{person}", people::update);
        route.delete("/people/{person}", people::destroy);
        route.post("/people/{person}/restoration", person_restorations::store);
        route.post("/comments", comments::store);
        route.post("/comments/{comment}/like", comment_likes::store);
        route.delete("/comments/{comment}/like", comment_likes::destroy);
        route.post("/comments/{comment}/pin", comment_pins::store);
        route.delete("/comments/{comment}/pin", comment_pins::destroy);
        route.delete("/logout", sessions::destroy);
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
