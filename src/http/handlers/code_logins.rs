use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::login_codes;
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

/// Signs in with an emailed code. A code works once, and five attempts use it up.
pub async fn store(auth: Auth<User>, Valid(form): Valid<SignInWithCode>) -> laravel::Result<Redirect> {
    if !login_codes::redeem(&form.email, &form.code).await? {
        invalid!(code => "code_wrong");
    }

    let Some(user) = User::first_where(User::email.eq(&form.email)).await? else {
        invalid!(code => "code_wrong");
    };

    auth.login(&user).await?;

    Ok(Redirect::intended(home::show, ()))
}
