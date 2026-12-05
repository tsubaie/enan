use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::actions::notes::DeleteNotes;
use crate::models::{NotePolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeleteNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::delete_any, ()).await?;

    actions::notes::delete_many(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::delete_any, ()).await?;

    actions::notes::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
