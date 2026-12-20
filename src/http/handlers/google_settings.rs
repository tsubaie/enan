use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{SettingPolicy, User};

#[laravel::input]
#[validate(authorize(SettingPolicy::update))]
pub struct SaveGoogleSettings {
    #[validate(required, max_length(255), regex(r"\A\S+\z"))]
    pub client_id: String,
    /// Left empty, the saved secret is kept while the client ID stays the same.
    #[validate(max_length(1024))]
    pub client_secret: Option<String>,
}

/// ADMIN-B65: saves the workspace's Google OAuth client, encrypting its secret at rest.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<SaveGoogleSettings>) -> laravel::Result<Redirect> {
    if !actions::sign_in_methods::save_google_client(&user, input.client_id, input.client_secret).await? {
        invalid!(client_secret => "required");
    }

    Ok(Redirect::back())
}

/// ADMIN-B65: removes the saved Google OAuth client, falling back to the environment's if set.
pub async fn destroy(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(SettingPolicy::update, ()).await?;

    actions::sign_in_methods::remove_google_client(&user).await?;

    Ok(Redirect::back())
}
