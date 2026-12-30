use laravel::prelude::*;

use crate::actions;
use crate::actions::comments::NewComment;
use crate::models::{Comment, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewComment>) -> laravel::Result<Redirect> {
    actions::comments::add(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::delete(&user, &comment).await?;

    Ok(Redirect::back())
}
