use laravel::http::Download;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{Note, NotePolicy, User};
use crate::support::export::Format;

pub async fn show(
    user: Authenticated<User>,
    Params((note, format)): Params<(Uuid, Format)>,
) -> laravel::Result<Download> {
    let note = Note::find_or_fail(note).await?;

    user.authorize(NotePolicy::view, &note).await?;

    let (name, file) = actions::notes::export(note, format).await?;

    Ok(Download::new(name, file))
}
