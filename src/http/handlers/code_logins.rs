use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::{login_codes, sign_in_methods};
use crate::http::handlers::home;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct SignInWithCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    code: String,
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<SignInWithCode>) -> laravel::Result<Redirect> {
    if !sign_in_methods::is_enabled("code").await? {
        laravel::abort!(404);
    }
    if !login_codes::redeem(&form.email, &form.code).await? {
        sign_in_methods::record_failure(&form.email, "code").await?;
        invalid!(code => "code_wrong");
    }

    let Some(user) = User::first_where(User::email.eq(&form.email) & User::is_active.eq(true)).await? else {
        invalid!(code => "code_wrong");
    };

    sign_in_methods::record(&user, "code").await?;

    auth.login(&user).await?;

    Ok(Redirect::intended(home::show, ()))
}
