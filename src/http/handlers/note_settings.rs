use laravel::inertia::Page;
use laravel::prelude::*;

use super::settings;
use crate::models::User;

/// ADMIN-B08, ADMIN-B30: the note types and templates editors.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    settings::page(&user, &request, "admin/Notes").await
}
