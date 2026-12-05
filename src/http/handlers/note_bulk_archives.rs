use laravel::prelude::*;

use crate::actions;
use crate::actions::notes::ArchiveNotes;
use crate::models::{NotePolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<ArchiveNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update_any, ()).await?;

    actions::notes::archive_many(&user, input).await?;

    Ok(Redirect::back())
}
