use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{MailSettingsPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B61: "Send test email" sends to the administrator's own address and says where it went.
pub async fn store(user: Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    user.authorize(MailSettingsPolicy::update, ()).await?;

    if let Err(reason) = actions::mail_settings::send_test(&user, Locale::of(&request)).await? {
        invalid!(mail => reason);
    }

    inertia::flash("mail_test_sent", user.email.clone())?;

    Ok(Redirect::back())
}
