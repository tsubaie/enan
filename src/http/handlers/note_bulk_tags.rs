use laravel::inertia;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::notes::Tagging;
use crate::models::{NotePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct TagNotes {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
    #[validate(required, max_length(50))]
    pub tag: String,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<TagNotes>) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update_any, ()).await?;

    match actions::notes::tag_many(&user, &input.ids, &input.tag).await? {
        Tagging::Done => Ok(Redirect::back()),
        Tagging::Full(titles) => {
            inertia::flash("refused", titles)?;

            invalid!(tag => "tag_limit")
        }
    }
}
