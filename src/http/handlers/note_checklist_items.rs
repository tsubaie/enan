use laravel::prelude::*;
use serde::Deserialize;

use super::notes::AtRevision;
use super::people::saved;
use crate::actions;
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
    user.authorize(NotePolicy::update_content, &note).await?;

    match actions::notes::toggle_item(&user, &note, params.index, input.revision).await? {
        Some(toggled) => saved(toggled),
        None => Err(laravel::abort(404)),
    }
}
