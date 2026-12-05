use laravel::inertia::Page;
use laravel::prelude::*;

use super::settings;
use crate::models::User;

pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    settings::page(&user, &request, "admin/Tasks").await
}
