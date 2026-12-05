use laravel::prelude::*;

use super::people::saved;
use crate::actions;
use crate::actions::notes::AtRevision;
use crate::models::{Note, NotePolicy, User};

pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<AtRevision>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;

    saved(actions::notes::archive(&user, &note, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<AtRevision>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;

    saved(actions::notes::unarchive(&user, &note, input).await?)
}
