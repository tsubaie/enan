use laravel::inertia::Page;
use laravel::prelude::*;

use super::settings;
use crate::models::User;

/// ADMIN-B09: when a KPI counts as on target.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    settings::page(&user, &request, "admin/Objectives").await
}
