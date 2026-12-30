use laravel::prelude::*;

use crate::actions;
use crate::models::{Comment, User};

pub async fn store(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::like(&user, &comment).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::unlike(&user, &comment).await?;

    Ok(Redirect::back())
}
