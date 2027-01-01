use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::{NoContent, header};
use laravel::prelude::*;
use laravel::validation::invalid;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::mobile;
use crate::models::User;

// The code and the verifier are `Password`s, which keeps them out of logs and old input.
#[laravel::input]
#[derive(JsonSchema)]
#[validate(anyone)]
pub struct Exchange {
    #[validate(required)]
    #[schemars(with = "String")]
    code: Password,
    #[validate(required)]
    #[schemars(with = "String")]
    code_verifier: Password,
    #[validate(required, max_length(100))]
    device_name: String,
}

#[derive(Serialize, JsonSchema)]
pub struct Issued {
    /// Shown this once. It goes into the `Authorization` header of every later call.
    token: String,
}

/// MOBILE-B09: the app's code for a token. Every failure gives the same answer.
pub async fn store(Valid(input): Valid<Exchange>) -> laravel::Result<Response> {
    let Some(token) = mobile::exchange(&input.code, &input.code_verifier, &input.device_name).await? else {
        invalid!(code => "code_invalid");
    };

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(Issued {
            token: token.plain_text().to_owned(),
        }),
    )
        .into_response())
}

/// MOBILE-B11: signing out in the app.
pub async fn destroy(auth: Auth<User>) -> laravel::Result<NoContent> {
    auth.token().await?.or_abort(401)?.revoke().await?;

    Ok(NoContent)
}
