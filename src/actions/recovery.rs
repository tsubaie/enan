use laravel::db;
use laravel::hash::Password;
use laravel::model::{create, update};
use serde_json::json;

use crate::actions::{audit, mobile, oauth, settings, users};
use crate::config::services::Operations;
use crate::models::{RecoveryToken, User};
use crate::support::digest::sha256;

/// ADMIN-B02: recovery exists only while the server's operator set `RECOVERY_TOKEN`.
pub fn is_offered() -> bool {
    laravel::config().section::<Operations>().recovery_token.is_some()
}

/// ADMIN-B02: sets a new password for an active administrator. The token works once: after that
/// the operator must set another. `Err` is the word the page shows.
pub async fn recover(token: &str, email: &str, password: &Password) -> laravel::Result<Result<(), &'static str>> {
    let config = laravel::config();
    let Some(configured) = &config.section::<Operations>().recovery_token else {
        return Ok(Err("not_found"));
    };
    let digest = sha256(configured);

    if sha256(token) != digest {
        return Ok(Err("forbidden"));
    }

    let result = db::transaction(async |_| {
        if RecoveryToken::query()
            .filter(RecoveryToken::token_hash.eq(&digest))
            .exists()
            .await?
        {
            return Ok(Err("state"));
        }
        let Some(mut user) = User::first_where(User::email.eq(email) & User::active_admins()).await? else {
            return Ok(Err("not_found"));
        };

        // Claim the single-use token before changing the password; the unique index on token_hash
        // ensures only one concurrent request can redeem it.
        create!(RecoveryToken { token_hash: &digest }).await?;
        update!(user { password }).await?;
        users::end_sessions(user.id).await?;
        oauth::disconnect_user(user.id).await?;
        mobile::end_all(&user).await?;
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
    .await;

    match result {
        Err(error) if db::is_unique_violation(&error) => Ok(Err("state")),
        other => other,
    }
}
