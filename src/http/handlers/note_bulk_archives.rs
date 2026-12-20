use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{NotePolicy, User};

#[laravel::input]
#[validate(authorize(NotePolicy::update_any))]
pub struct ArchiveNotes {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<ArchiveNotes>) -> laravel::Result<Redirect> {
    actions::notes::archive_many(&user, &input.ids).await?;

    Ok(Redirect::back())
}
