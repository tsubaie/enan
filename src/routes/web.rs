use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    code_logins, comment_likes, comment_pins, comments, committee_orders, committee_restorations, committees, home,
    locale, login_codes, note_archives, note_bulk_archives, note_bulk_tags, note_checklist_items, note_deletions,
    note_exports, note_people, note_restorations, note_tasks, notes, people, person_deletions, person_restorations,
    sessions, task_completions, task_deletions, task_groups, task_promotions, task_reopenings, task_restorations,
    task_subtask_orders, tasks,
};
use crate::http::handlers::{
    kpi_orders, kpi_readings, kpi_restorations, kpi_targets, kpis, objective_orders, objectives,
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
        route.get("/notes", notes::index);
        route.post("/notes", notes::store);
        route.post("/notes/deletions", note_deletions::store);
        route.delete("/notes/deletions/{op}", note_deletions::destroy);
        route.post("/notes/archives", note_bulk_archives::store);
        route.post("/notes/tags", note_bulk_tags::store);
        route.patch("/notes/{note}", notes::update);
        route.delete("/notes/{note}", notes::destroy);
        route.post("/notes/{note}/restoration", note_restorations::store);
        route.post("/notes/{note}/archive", note_archives::store);
        route.delete("/notes/{note}/archive", note_archives::destroy);
        route.patch("/notes/{note}/checklist-items/{index}", note_checklist_items::update);
        route.get("/notes/{note}/exports/{format}", note_exports::show);
        route.post("/notes/{note}/people", note_people::store);
        route.post("/notes/{note}/tasks", note_tasks::store);
        route.put("/notes/{note}/tasks/{task}", note_tasks::update);
        route.delete("/notes/{note}/tasks/{task}", note_tasks::destroy);
        route.get("/committees", committees::index);
        route.post("/committees", committees::store);
        route.put("/committees/order", committee_orders::update);
        route.patch("/committees/{committee}", committees::update);
        route.delete("/committees/{committee}", committees::destroy);
        route.post("/committees/{committee}/restoration", committee_restorations::store);
        route.get("/kpis", kpis::index);
        route.post("/kpis", kpis::store);
        route.put("/kpis/order", kpi_orders::update);
        route.patch("/kpis/{kpi}", kpis::update);
        route.delete("/kpis/{kpi}", kpis::destroy);
        route.post("/kpis/{kpi}/restoration", kpi_restorations::store);
        route.post("/kpis/{kpi}/readings", kpi_readings::store);
        route.patch("/kpis/{kpi}/readings/{reading}", kpi_readings::update);
        route.delete("/kpis/{kpi}/readings/{reading}", kpi_readings::destroy);
        route.put("/kpis/{kpi}/targets", kpi_targets::update);
        route.get("/admin/objectives", objectives::index);
        route.post("/admin/objectives", objectives::store);
        route.put("/admin/objectives/order", objective_orders::update);
        route.patch("/admin/objectives/{objective}", objectives::update);
        route.delete("/admin/objectives/{objective}", objectives::destroy);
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
