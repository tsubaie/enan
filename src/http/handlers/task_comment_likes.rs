use laravel::prelude::*;

use super::task_comments::on_task;
use crate::actions;
use crate::models::{Comment, Task, User};

pub async fn store(user: Authenticated<User>, task: Task, comment: Comment) -> laravel::Result<Redirect> {
    on_task(&user, &task, &comment).await?;

    actions::comments::like(&user, &comment).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, task: Task, comment: Comment) -> laravel::Result<Redirect> {
    on_task(&user, &task, &comment).await?;

    actions::comments::unlike(&user, &comment).await?;

    Ok(Redirect::back())
}
