use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::actions::people::DeletePeople;
use crate::models::{PersonPolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeletePeople>) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::delete_any, ()).await?;

    actions::people::delete_many(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::delete_any, ()).await?;

    actions::people::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
