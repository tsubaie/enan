use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{NotePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteNotes {
    #[validate(required)]
    pub op: Uuid,
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeleteNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::delete_any, ()).await?;

    actions::notes::delete_many(&user, input.op, &input.ids).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::delete_any, ()).await?;

    actions::notes::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
