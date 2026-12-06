use laravel::prelude::*;

use super::notes::DeleteNote;
use super::people::saved;
use crate::actions;
use crate::models::{Note, NotePolicy, User};

pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<DeleteNote>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::restore, &note).await?;

    saved(actions::notes::restore(&user, &note, input.revision, input.op).await?)
}
