use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    // User::factory().count(10).create().await?;

    // The local administrator for trying the app; change the password after the first sign-in.
    create!(User::factory() {
        name: "Admin",
        email: "admin@example.local",
        password: "ChangeMe123!",
    })
    .await?;

    Ok(())
}
