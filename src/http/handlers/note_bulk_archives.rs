use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{NotePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct ArchiveNotes {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<ArchiveNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update_any, ()).await?;

    actions::notes::archive_many(&user, &input.ids).await?;

    Ok(Redirect::back())
}
