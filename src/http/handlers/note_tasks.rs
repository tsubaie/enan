use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::notes::tasks::NewNoteTask;
use crate::models::{Note, NotePolicy, Task, TaskPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    note: Note,
    Valid(input): Valid<NewNoteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(NotePolicy::update, &note).await?;
    user.authorize(TaskPolicy::create, ()).await?;

    if actions::notes::tasks::add(&user, &note, input).await?.is_none() {
        invalid!(title => "rule_violation");
    }

    Ok(Redirect::back())
}

/// TASKS-B22: an existing task is given to the note.
pub async fn update(
    user: Authenticated<User>,
    Params((note, task)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Redirect> {
    let (note, task) = found(&user, note, task).await?;

    if !actions::notes::tasks::attach(&user, &note, &task).await? {
        invalid!(task => "rule_violation");
    }

    Ok(Redirect::back())
}

pub async fn destroy(
    user: Authenticated<User>,
    Params((note, task)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Redirect> {
    let (note, task) = found(&user, note, task).await?;

    actions::notes::tasks::detach(&user, &note, &task).await?;

    Ok(Redirect::back())
}

async fn found(user: &User, note: Uuid, task: Uuid) -> laravel::Result<(Note, Task)> {
    let note = Note::find_or_fail(note).await?;
    let task = Task::find_or_fail(task).await?;

    user.authorize(NotePolicy::update, &note).await?;
    user.authorize(TaskPolicy::update, &task).await?;

    Ok((note, task))
}
