use laravel::prelude::*;
use serde::Deserialize;

use super::people::saved;
use crate::actions;
use crate::actions::notes::AtRevision;
use crate::models::{Note, NotePolicy, User};

#[derive(Deserialize)]
pub struct ChecklistItemParams {
    index: usize,
}

pub async fn update(
    user: Authenticated<User>,
    note: Note,
    Params(params): Params<ChecklistItemParams>,
    Valid(input): Valid<AtRevision>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;

    match actions::notes::toggle_item(&user, &note, params.index, input).await? {
        Some(toggled) => saved(toggled),
        None => Err(laravel::abort(404)),
    }
}
