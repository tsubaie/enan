use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{Note, NotePolicy, Task, TaskPolicy, User};

#[laravel::input]
#[validate(authorize(NotePolicy::view, route("note")))]
pub struct NewNoteTask {
    #[validate(required, max_length(500))]
    pub title: String,
}

pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<NewNoteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;
    user.authorize(TaskPolicy::create, ()).await?;

    if actions::notes::tasks::add(&user, &note, input.title).await?.is_none() {
        invalid!(title => "rule_violation");
    }

    Ok(Redirect::back())
}

/// TASKS-B22: an existing task is given to the note.
pub async fn update(user: Authenticated<User>, note: Note, task: Task) -> laravel::Result<Redirect> {
    authorize(&user, &note, &task).await?;

    if !actions::notes::tasks::attach(&user, &note, &task).await? {
        invalid!(task => "rule_violation");
    }

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, note: Note, task: Task) -> laravel::Result<Redirect> {
    authorize(&user, &note, &task).await?;

    actions::notes::tasks::detach(&user, &note, &task).await?;

    Ok(Redirect::back())
}

async fn authorize(user: &User, note: &Note, task: &Task) -> laravel::Result<()> {
    user.authorize(NotePolicy::update, note).await?;
    user.authorize(TaskPolicy::update, task).await
}
