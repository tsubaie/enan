use laravel::prelude::*;
use laravel::str::Uuid;

use super::people::saved;
use crate::actions;
use crate::actions::notes::AtRevision;
use crate::models::{Note, NotePolicy, User};

pub async fn update(
    user: Authenticated<User>,
    Params((note, index)): Params<(Uuid, usize)>,
    Valid(input): Valid<AtRevision>,
) -> laravel::Result<Redirect> {
    let note = Note::find_or_fail(note).await?;

    user.authorize(NotePolicy::update, &note).await?;

    match actions::notes::toggle_item(&user, &note, index, input).await? {
        Some(toggled) => saved(toggled),
        None => Err(laravel::abort(404)),
    }
}
