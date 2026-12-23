use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Person, User};

/// Sample members for local work: something to choose from wherever members are picked.
const NAMES: &[(&str, &str)] = &[
    ("سارة العتيبي", "sara"),
    ("محمد القحطاني", "mohammed"),
    ("نورة الدوسري", "noura"),
    ("عبدالله الشهري", "abdullah"),
    ("ريم الحربي", "reem"),
    ("فيصل المطيري", "faisal"),
    ("Lina Haddad", "lina"),
    ("Omar Khalil", "omar"),
];

#[seeder]
pub async fn members() -> laravel::Result<()> {
    // Their password is the factory's, so they are never created on a server.
    if !laravel::config().app.env.is_local() {
        return Err(laravel::Error::msg("sample members are for a local environment only"));
    }

    for (name, handle) in NAMES {
        let email = format!("{handle}@example.local");
        if User::query().filter(User::email.eq(&email)).exists().await? {
            continue;
        }

        let user = create!(User::factory() { name: *name, email: email }).await?;
        create!(Person::factory().named(name).assignable() { user_id: user.id }).await?;
    }

    Ok(())
}
