use laravel::http::Download;
use laravel::prelude::*;
use serde::Deserialize;

use crate::actions;
use crate::models::{Note, NotePolicy, User};
use crate::support::export::Format;

#[derive(Deserialize)]
pub struct ExportParams {
    format: Format,
}

pub async fn show(
    user: Authenticated<User>,
    note: Note,
    Params(params): Params<ExportParams>,
) -> laravel::Result<Download> {
    user.authorize(NotePolicy::view, &note).await?;

    let (name, file) = actions::notes::export(note, params.format).await?;

    Ok(Download::new(name, file))
}
