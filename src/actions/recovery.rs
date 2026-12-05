use laravel::db;
use laravel::hash::Password;
use laravel::model::{create, update};
use serde_json::json;

use crate::actions::{audit, settings, users};
use crate::config::services::Operations;
use crate::models::{RecoveryToken, User};
use crate::support::digest::sha256;

#[laravel::input]
#[validate(anyone)]
pub struct Recovery {
    #[validate(required, max_length(256))]
    pub token: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(320))]
    pub email: String,
    #[validate(required, min_length(12), max_length(256))]
    pub password: Password,
}

/// ADMIN-B02: recovery exists only while the server's operator set `RECOVERY_TOKEN`.
pub fn is_offered() -> bool {
    laravel::config().section::<Operations>().recovery_token.is_some()
}

/// ADMIN-B02: sets a new password for an active administrator. The token works once: after that
/// the operator must set another. `Err` is the word the page shows.
pub async fn recover(input: &Recovery) -> laravel::Result<Result<(), &'static str>> {
    let config = laravel::config();
    let Some(configured) = &config.section::<Operations>().recovery_token else {
        return Ok(Err("not_found"));
    };
    let digest = sha256(configured);

    if sha256(&input.token) != digest {
        return Ok(Err("forbidden"));
    }

    db::transaction(async |_| {
        if RecoveryToken::query()
            .filter(RecoveryToken::token_hash.eq(&digest))
            .exists()
            .await?
        {
            return Ok(Err("state"));
        }
        let Some(mut user) = User::first_where(User::email.eq(&input.email) & User::active_admins()).await? else {
            return Ok(Err("not_found"));
        };

        update!(user {
            password: &input.password,
            password_changed_at: laravel::now(),
        })
        .await?;
        users::end_sessions(user.id).await?;
        create!(RecoveryToken { token_hash: &digest }).await?;
        audit::record_change(Some(&user), "user.recovered", user.id, json!({})).await?;

        // ADMIN-B64: the new password must be usable, so password sign-in comes back on.
        let mut methods: Vec<String> =
            serde_json::from_value(settings::get("auth.sign_in_methods").await?).unwrap_or_default();

        if !methods.iter().any(|method| method == "password") {
            methods.insert(0, "password".to_owned());
            settings::write(Some(&user), "auth.sign_in_methods", &json!(methods)).await?;
        }

        Ok(Ok(()))
    })
    .await
}
