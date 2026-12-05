use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::notes::{TagNotes, Tagging};
use crate::models::{NotePolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<TagNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update_any, ()).await?;

    match actions::notes::tag_many(&user, input).await? {
        Tagging::Done => Ok(Redirect::back()),
        Tagging::Full(titles) => {
            inertia::flash("refused", titles)?;

            invalid!(tag => "tag_limit")
        }
    }
}
