use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::people::NewPerson;
use crate::models::{Note, NotePolicy, PersonKind, PersonPolicy, User};

#[laravel::input]
#[validate(authorize(PersonPolicy::create))]
pub struct MentionedName {
    #[validate(required, max_length(500))]
    pub full_name: String,
}

/// NOTES-B08: a name typed after `@` that is nobody's yet becomes a person the note can mention.
/// A name the directory already holds, in any spelling the search folds together, is refused: the
/// mention is of that person, by their name as it is written there.
pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<MentionedName>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;

    let added = actions::people::create(
        &user,
        NewPerson {
            full_name: input.full_name.trim().to_owned(),
            kind: PersonKind::External,
            is_assignable: false,
            notes: None,
            confirm_duplicate: false,
        },
    )
    .await?;

    if added.is_none() {
        invalid!(full_name => "duplicate");
    }

    Ok(Redirect::back())
}
