use laravel::prelude::*;

use crate::actions;
use crate::models::{Comment, User};

pub async fn store(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::pin(&user, &comment, true).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::pin(&user, &comment, false).await?;

    Ok(Redirect::back())
}
