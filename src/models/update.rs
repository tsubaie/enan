use laravel::auth::policy;

use crate::models::User;

/// ADMIN-B56: installing a release replaces the running app, so it is an administrator's.
pub struct UpdatePolicy;

#[policy]
impl UpdatePolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn create(user: &User) -> bool {
        user.is_admin()
    }
}
